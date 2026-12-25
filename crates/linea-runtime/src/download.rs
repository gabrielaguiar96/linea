//! What Linea downloads on first use, verified before use: each file is written to `.part`, checked against its pinned
//! sha256 and only then renamed into place; an archive is unpacked beside its place and only then takes it.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::RuntimeError;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// No overall timeout (the model is 504 MB); a stalled download fails after this long without data.
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// One provisioning per target path at a time in this process: concurrent callers of the same
/// model or release wait for the first one, then find it in place. Two never write the same `.part`.
pub async fn lock_target(path: &Path) -> tokio::sync::OwnedMutexGuard<()> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> = OnceLock::new();
    let lock = LOCKS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(path.to_path_buf())
        .or_default()
        .clone();
    lock.lock_owned().await
}

fn download_error(error: impl std::fmt::Display) -> RuntimeError {
    RuntimeError::Download(error.to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Download `url` to `dest`: written to `dest.part`, checked against `sha256`, then renamed. A
/// `.part` left by a call that failed or was dropped (a track change during the first model
/// download) is continued by the next call; a whole file with the wrong hash is discarded.
///
/// The part is locked (`lock_target`) for the whole call, and the lock goes with the one blocking
/// task that writes the part, hashes it from the disk and renames it. A call that is dropped stops
/// streaming, but that task still finishes the write in hand (and a check or rename it began), and
/// only then frees the part. So no write of an earlier call can land once the next call holds the
/// part: it reads the part's length, asks for the rest, and writes from exactly that byte. When
/// that task finished the whole download (a `dest` with the right hash), the next call uses it.
pub async fn download_verified(
    url: &str,
    sha256: &str,
    dest: &Path,
    progress: impl Fn(u8) + Send,
) -> Result<PathBuf, RuntimeError> {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let part = dest.with_file_name(format!("{name}.part"));
    let lock = lock_target(&part).await;
    // A call dropped at the end of its download may have renamed its verified part into place
    // while this one waited for the part (its own look for `dest` came first): it is used as is.
    // Only when it hashes right: a file with other bytes there is downloaded over.
    if dest.is_file() {
        let (path, expected) = (dest.to_path_buf(), sha256.to_string());
        let in_place = tokio::task::spawn_blocking(move || sha256_of(&path).is_ok_and(|actual| actual == expected))
            .await
            .map_err(|error| RuntimeError::Io(std::io::Error::other(error)))?;
        if in_place {
            return Ok(dest.to_path_buf());
        }
    }
    let have = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
    let rest = request_rest(url, &part, have).await?;
    let (chunks, received) = tokio::sync::mpsc::channel(CHUNKS_IN_FLIGHT);
    let target = Target { part, dest: dest.to_path_buf(), name, sha256: sha256.to_string() };
    let at = rest.as_ref().map(|(_, from)| *from);
    let writer = tokio::task::spawn_blocking(move || write_and_verify(lock, &target, at, received));
    let streamed = match rest {
        Some((response, from)) => stream(response, from, &chunks, &progress).await,
        None => Ok(()),
    };
    if streamed.is_ok() {
        // The end of the stream: only now may the writer check and rename the part.
        let _ = chunks.send(None).await;
    }
    drop(chunks);
    let written = writer.await.map_err(|error| RuntimeError::Io(std::io::Error::other(error)))?;
    streamed?;
    written?;
    Ok(dest.to_path_buf())
}

/// Chunks handed to the writer and not written yet: a bound on the memory a slow disk can take.
const CHUNKS_IN_FLIGHT: usize = 16;

/// Where one download goes, and what it must hash to.
struct Target {
    part: PathBuf,
    dest: PathBuf,
    name: String,
    sha256: String,
}

/// Ask `url` for what `part` lacks after its first `have` bytes (`Range: bytes=<have>-`). By the
/// answer (HTTP semantics, not a retry):
/// - 206 from that byte: the rest, written from `have`;
/// - 416: nothing is left to send, the part is already whole (`None`);
/// - 200: the server sends the whole file, which replaces the part (written from 0);
/// - a 206 that does not start at that byte: the part cannot be continued from this server, so it
///   is deleted and the next call starts over.
async fn request_rest(url: &str, part: &Path, have: u64) -> Result<Option<(reqwest::Response, u64)>, RuntimeError> {
    let client = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .build()
        .map_err(download_error)?;
    let mut request = client.get(url);
    if have > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
    }
    let response = request.send().await.map_err(download_error)?;
    if have > 0 && response.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        return Ok(None);
    }
    let response = response.error_for_status().map_err(download_error)?;
    let resumed = have > 0 && response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if resumed && range_start(&response) != Some(have) {
        // Removed before this returns (not on the blocking pool): a dropped call leaves nothing
        // in flight on the part once its lock is free.
        std::fs::remove_file(part)?;
        return Err(RuntimeError::Download(format!("{url}: the server did not continue from byte {have}")));
    }
    Ok(Some((response, if resumed { have } else { 0 })))
}

/// Hand the body to the writer chunk by chunk, reporting `progress` (0–100 of the whole file) each
/// time the percent changes. A writer that stopped (its error is the call's) ends the stream.
async fn stream(
    mut response: reqwest::Response,
    from: u64,
    chunks: &tokio::sync::mpsc::Sender<Option<Vec<u8>>>,
    progress: &(impl Fn(u8) + Send),
) -> Result<(), RuntimeError> {
    let mut done = from;
    let total = whole_size(response.content_length(), done);
    let mut shown = None;
    while let Some(chunk) = response.chunk().await.map_err(download_error)? {
        done += chunk.len() as u64;
        if chunks.send(Some(chunk.to_vec())).await.is_err() {
            return Ok(());
        }
        if let Some(total) = total {
            let percent = (done.saturating_mul(100) / total).min(100) as u8;
            if shown != Some(percent) {
                shown = Some(percent);
                progress(percent);
            }
        }
    }
    Ok(())
}

/// The size of the whole file, `rest` being what the server says is still to come after `from`. `None`: it says nothing, or no
/// size there could be.
pub(crate) fn whole_size(rest: Option<u64>, from: u64) -> Option<u64> {
    rest.filter(|rest| *rest > 0)?.checked_add(from)
}

/// The first byte of a 206 answer (`Content-Range: bytes <first>-<last>/<size>`).
fn range_start(response: &reqwest::Response) -> Option<u64> {
    let value = response.headers().get(reqwest::header::CONTENT_RANGE)?.to_str().ok()?;
    value.strip_prefix("bytes ")?.split('-').next()?.trim().parse().ok()
}

/// The blocking half of [`download_verified`], holding the part's `lock` until it returns. Writes
/// the chunks into the part from byte `at` (`None`: the part is already whole, nothing is written);
/// once the stream's end (`None`) arrives, syncs the part, hashes it from the disk, and renames it
/// to `dest`, or deletes it when the hash is wrong. A stream that stops without its end (the call
/// failed or was dropped) leaves the part as it is, for the next call to continue.
fn write_and_verify(
    lock: tokio::sync::OwnedMutexGuard<()>,
    target: &Target,
    at: Option<u64>,
    mut chunks: tokio::sync::mpsc::Receiver<Option<Vec<u8>>>,
) -> Result<(), RuntimeError> {
    use std::io::{Seek, Write};
    if let Some(at) = at {
        let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(false).open(&target.part)?;
        // At `at` exactly, never appended: what lies past it is not this download's.
        file.set_len(at)?;
        file.seek(std::io::SeekFrom::Start(at))?;
        loop {
            match chunks.blocking_recv() {
                Some(Some(chunk)) => file.write_all(&chunk)?,
                Some(None) => break,
                None => return Err(RuntimeError::Download(format!("{}: the download stopped", target.name))),
            }
        }
        file.sync_all()?;
    }
    let actual = sha256_of(&target.part)?;
    if actual != target.sha256 {
        let _ = std::fs::remove_file(&target.part);
        return Err(RuntimeError::Checksum { name: target.name.clone(), expected: target.sha256.clone(), actual });
    }
    std::fs::rename(&target.part, &target.dest)?;
    drop(lock);
    Ok(())
}

/// The sha256 of what `path` holds, read from the disk.
fn sha256_of(path: &Path) -> Result<String, RuntimeError> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&buf[..n]);
    }
}

/// What a release archive holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveLayout {
    /// One folder, named after the archive.
    Named,
    /// One folder with this other name.
    Folder(&'static str),
    /// The files themselves.
    Flat,
}

/// Download and unpack a release archive (`.tar.gz` or `.zip`, holding one folder named after it)
/// into `bin_dir`; the folder appears only once complete. Returns the folder.
pub async fn install_archive(bin_dir: &Path, url: &str, asset: &str, sha256: &str) -> Result<PathBuf, RuntimeError> {
    install_archive_with(bin_dir, url, asset, sha256, ArchiveLayout::Named, |_| {}, || {}).await
}

/// [`install_archive`] for any [`ArchiveLayout`] (the folder made is named after the archive all the same), telling
/// `progress` of the download (0–100) and running `before_unpack` on the blocking thread right before the unpack
/// (the tests hold the unpack there to drop the call in the middle of it).
pub async fn install_archive_with(
    bin_dir: &Path,
    url: &str,
    asset: &str,
    sha256: &str,
    layout: ArchiveLayout,
    progress: impl Fn(u8) + Send,
    before_unpack: impl FnOnce() + Send + 'static,
) -> Result<PathBuf, RuntimeError> {
    let stem = asset.strip_suffix(".tar.gz").or_else(|| asset.strip_suffix(".zip")).ok_or_else(|| RuntimeError::Archive(asset.into()))?;
    let folder = bin_dir.join(stem);
    let only_caller = lock_target(&folder).await;
    // Only a complete unpack is ever renamed to this name.
    if folder.is_dir() {
        return Ok(folder);
    }
    tokio::fs::create_dir_all(bin_dir).await?;
    let archive = download_verified(url, sha256, &bin_dir.join(asset), progress).await?;
    let staging = bin_dir.join(format!("{stem}.part"));
    let (target, stem) = (folder.clone(), stem.to_string());
    // The lock goes with the unpack: a call dropped meanwhile still unpacks, renames and cleans
    // up before the next call may look at the folder, the staging folder or the archive.
    tokio::task::spawn_blocking(move || {
        let _only_caller = only_caller;
        before_unpack();
        let unpacked = unpack(&archive, &staging).and_then(|()| {
            let inner = match layout {
                ArchiveLayout::Named => staging.join(&stem),
                ArchiveLayout::Folder(name) => staging.join(name),
                ArchiveLayout::Flat => staging.clone(),
            };
            if !inner.is_dir() {
                return Err(RuntimeError::Archive(format!("{stem}: no folder {:?}", inner.file_name().unwrap_or_default())));
            }
            std::fs::rename(&inner, &target).map_err(RuntimeError::from)
        });
        let _ = std::fs::remove_dir_all(&staging);
        let _ = std::fs::remove_file(&archive);
        unpacked
    })
    .await
    .map_err(|error| RuntimeError::Archive(error.to_string()))??;
    Ok(folder)
}

/// Unpack `archive` into a fresh `into`. Both formats refuse entries that would land outside it.
fn unpack(archive: &Path, into: &Path) -> Result<(), RuntimeError> {
    let archive_error = |error: &dyn std::fmt::Display| RuntimeError::Archive(format!("{}: {error}", archive.display()));
    if into.exists() {
        std::fs::remove_dir_all(into)?;
    }
    std::fs::create_dir_all(into)?;
    let file = std::fs::File::open(archive)?;
    if archive.extension().is_some_and(|ext| ext == "zip") {
        let mut zip = zip::ZipArchive::new(file).map_err(|e| archive_error(&e))?;
        zip.extract(into).map_err(|e| archive_error(&e))
    } else {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        tar.set_preserve_permissions(true);
        tar.unpack(into).map_err(|e| archive_error(&e))
    }
}
