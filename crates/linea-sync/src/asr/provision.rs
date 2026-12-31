//! The model and the CrispASR binary, downloaded on first use and verified before use: each file is
//! written to `.part`, checked against its pinned sha256 and only then renamed into place.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::{is_full, AsrError, Backend};

/// The Cohere Transcribe 2 Nano GGUF (q8_0), pinned to a revision of `cstr/cohere-transcribe-2.0-nano-GGUF`.
pub(crate) const MODEL_FILE: &str = "cohere-transcribe-2-nano-q8_0.gguf";
const MODEL_URL: &str = "https://huggingface.co/cstr/cohere-transcribe-2.0-nano-GGUF/resolve/9a191d6b52e9f34aeb69411cb801c0ec4931f857/cohere-transcribe-2-nano-q8_0.gguf";
pub(crate) const MODEL_SHA256: &str = "190d17c4cc5eb57cea55d4b8dae41ec1c033c6f7e8a7bd1efcd526d0cc4e9037";
/// CrispASR v0.8.57 (commit 328e046), the official release builds.
const CRISPASR_RELEASE: &str = "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.57";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// No overall timeout (the model is 504 MB); a stalled download fails after this long without data.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(60);

const MB: u64 = 1_000_000;
/// What a download leaves free on the disk, at least: Linea never fills it.
const SPARE: u64 = 50 * MB;
/// What the model leaves free, so that what comes after it fits too: both CrispASR builds (390 MB at their most, on Linux), yt-dlp
/// (40 MB), a song, and [`SPARE`].
const BESIDE_THE_MODEL: u64 = 600 * MB;
/// What a CrispASR archive leaves free: it is unpacked beside itself (216 MB at most, Linux's Vulkan build).
const UNPACKED: u64 = 230 * MB;

/// One provisioning per target path at a time in this process: concurrent callers of the same
/// model or release wait for the first one, then find it in place. Two never write the same `.part`.
pub(crate) async fn lock_target(path: &Path) -> tokio::sync::OwnedMutexGuard<()> {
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

/// The model in `<cache>/models`, downloaded first when missing; `progress` gets 0–100.
pub async fn ensure_model(cache: &Path, progress: impl Fn(u8) + Send) -> Result<PathBuf, AsrError> {
    let dir = cache.join("models");
    let model = dir.join(MODEL_FILE);
    let _only_caller = lock_target(&model).await;
    // Only a verified download is ever renamed to this name.
    if model.is_file() {
        return Ok(model);
    }
    tokio::fs::create_dir_all(&dir).await?;
    download_leaving(BESIDE_THE_MODEL, linea_proc::free_space, MODEL_URL, MODEL_SHA256, &model, progress).await
}

/// The CrispASR v0.8.57 binary. Linux and Windows: the release build for `backend`, kept with its
/// folder (the libraries next to it) in `<cache>/bin`. Mac: `mac_binary`, always Metal.
pub async fn ensure_crispasr(cache: &Path, backend: Backend, mac_binary: Option<&Path>) -> Result<PathBuf, AsrError> {
    if cfg!(target_os = "macos") {
        // There is no macOS release build: scripts/macos/build-crispasr.sh makes one (Metal), and the caller says where it is.
        return mac_binary.filter(|bin| bin.is_file()).map(Path::to_path_buf).ok_or_else(|| AsrError::NoMacBinary(mac_binary.map(Path::to_path_buf)));
    }
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let (asset, sha256) = crispasr_asset(os, arch, backend).ok_or_else(|| AsrError::Unsupported(format!("{os} {arch}")))?;
    let folder = install_archive(&cache.join("bin"), &format!("{CRISPASR_RELEASE}/{asset}"), asset, sha256).await?;
    Ok(folder.join(if os == "windows" { "crispasr.exe" } else { "crispasr" }))
}

/// The release asset and its sha256 for an OS and architecture (`std::env::consts`).
pub(crate) fn crispasr_asset(os: &str, arch: &str, backend: Backend) -> Option<(&'static str, &'static str)> {
    Some(match (os, arch, backend) {
        ("linux", "x86_64", Backend::Vulkan) => {
            ("crispasr-linux-x86_64-vulkan.tar.gz", "91b77cb22ad0f9a5a6ec292655525c7a0181dbc8c192957a5655279217ef0f60")
        }
        ("linux", "x86_64", Backend::Cpu) => {
            ("crispasr-linux-x86_64.tar.gz", "fbe7f34ce647eb0c76e020bc2295c37d17ae8f166a3a9f009c16877aaec838d4")
        }
        ("windows", "x86_64", Backend::Vulkan) => {
            ("crispasr-windows-x86_64-vulkan.zip", "71170db79c9d0e42f1d652a98eabca19198e5eaceb517201437c9d28a38db568")
        }
        ("windows", "x86_64", Backend::Cpu) => {
            ("crispasr-windows-x86_64-cpu.zip", "08beddf6eb2fed9e4c099211945e0ddb591c16b8825edee46b664a2b2d04807e")
        }
        _ => return None,
    })
}

fn download_error(error: impl std::fmt::Display) -> AsrError {
    AsrError::Download(error.to_string())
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
pub(crate) async fn download_verified(
    url: &str,
    sha256: &str,
    dest: &Path,
    progress: impl Fn(u8) + Send,
) -> Result<PathBuf, AsrError> {
    download_leaving(SPARE, linea_proc::free_space, url, sha256, dest, progress).await
}

/// [`download_verified`], only where `leave` bytes are still `free` once all of it is there: with less, nothing is written
/// ([`AsrError::NoSpace`]). A disk that fills up meanwhile ends it too. Either way the part goes: it is room the person needs.
pub(crate) async fn download_leaving(
    leave: u64,
    free: fn(&Path) -> std::io::Result<u64>,
    url: &str,
    sha256: &str,
    dest: &Path,
    progress: impl Fn(u8) + Send,
) -> Result<PathBuf, AsrError> {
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
            .map_err(|error| AsrError::Io(std::io::Error::other(error)))?;
        if in_place {
            return Ok(dest.to_path_buf());
        }
    }
    let have = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
    let rest = request_rest(url, &part, have).await?;
    if let Some((response, from)) = &rest {
        // A server that does not say how much it sends, or a disk that does not say what it has: only writing tells.
        if let (Some(rest), Some(free)) = (response.content_length(), dest.parent().and_then(|dir| free(dir).ok())) {
            let need = rest + leave;
            // What is there of a part that is written over is room as well.
            let free = free + (have - from);
            if free < need {
                let _ = std::fs::remove_file(&part);
                return Err(AsrError::NoSpace { name, need, free });
            }
        }
    }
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
    let written = writer.await.map_err(|error| AsrError::Io(std::io::Error::other(error)))?;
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
async fn request_rest(url: &str, part: &Path, have: u64) -> Result<Option<(reqwest::Response, u64)>, AsrError> {
    let client = linea_core::http::client_builder()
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
        return Err(AsrError::Download(format!("{url}: the server did not continue from byte {have}")));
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
) -> Result<(), AsrError> {
    let mut done = from;
    let total = response.content_length().filter(|len| *len > 0).map(|len| len + done);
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

/// The first byte of a 206 answer (`Content-Range: bytes <first>-<last>/<size>`).
fn range_start(response: &reqwest::Response) -> Option<u64> {
    let value = response.headers().get(reqwest::header::CONTENT_RANGE)?.to_str().ok()?;
    value.strip_prefix("bytes ")?.split('-').next()?.trim().parse().ok()
}

/// The blocking half of [`download_verified`], holding the part's `lock` until it returns. Writes
/// the chunks into the part from byte `at` (`None`: the part is already whole, nothing is written);
/// once the stream's end (`None`) arrives, syncs the part, hashes it from the disk, and renames it
/// to `dest`, or deletes it when the hash is wrong. A stream that stops without its end (the call
/// failed or was dropped) leaves the part as it is, for the next call to continue; a disk that is full deletes it.
fn write_and_verify(
    lock: tokio::sync::OwnedMutexGuard<()>,
    target: &Target,
    at: Option<u64>,
    chunks: tokio::sync::mpsc::Receiver<Option<Vec<u8>>>,
) -> Result<(), AsrError> {
    if let Some(at) = at {
        let written = write_part(target, at, chunks);
        if written.as_ref().is_err_and(AsrError::is_disk_full) {
            let _ = std::fs::remove_file(&target.part);
        }
        written?;
    }
    let actual = sha256_of(&target.part)?;
    if actual != target.sha256 {
        let _ = std::fs::remove_file(&target.part);
        return Err(AsrError::Checksum { name: target.name.clone(), expected: target.sha256.clone(), actual });
    }
    std::fs::rename(&target.part, &target.dest)?;
    drop(lock);
    Ok(())
}

/// The chunks, from byte `at` of the part to the stream's end, and on the disk.
fn write_part(target: &Target, at: u64, mut chunks: tokio::sync::mpsc::Receiver<Option<Vec<u8>>>) -> Result<(), AsrError> {
    use std::io::{Seek, Write};
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(false).open(&target.part)?;
    // At `at` exactly, never appended: what lies past it is not this download's.
    file.set_len(at)?;
    file.seek(std::io::SeekFrom::Start(at))?;
    loop {
        match chunks.blocking_recv() {
            Some(Some(chunk)) => file.write_all(&chunk)?,
            Some(None) => break,
            None => return Err(AsrError::Download(format!("{}: the download stopped", target.name))),
        }
    }
    Ok(file.sync_all()?)
}

/// The sha256 of what `path` holds, read from the disk.
fn sha256_of(path: &Path) -> Result<String, AsrError> {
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

/// Download and unpack a release archive (`.tar.gz` or `.zip`, holding one folder named after it)
/// into `bin_dir`; the folder appears only once complete. Returns the folder.
pub(crate) async fn install_archive(bin_dir: &Path, url: &str, asset: &str, sha256: &str) -> Result<PathBuf, AsrError> {
    install_archive_with(bin_dir, url, asset, sha256, || {}).await
}

/// [`install_archive`], running `before_unpack` on the blocking thread right before the unpack
/// (the tests hold the unpack there to drop the call in the middle of it).
pub(crate) async fn install_archive_with(
    bin_dir: &Path,
    url: &str,
    asset: &str,
    sha256: &str,
    before_unpack: impl FnOnce() + Send + 'static,
) -> Result<PathBuf, AsrError> {
    let stem = asset.strip_suffix(".tar.gz").or_else(|| asset.strip_suffix(".zip")).ok_or_else(|| AsrError::Archive(asset.into()))?;
    let folder = bin_dir.join(stem);
    let only_caller = lock_target(&folder).await;
    // Only a complete unpack is ever renamed to this name.
    if folder.is_dir() {
        return Ok(folder);
    }
    tokio::fs::create_dir_all(bin_dir).await?;
    let archive = download_leaving(UNPACKED, linea_proc::free_space, url, sha256, &bin_dir.join(asset), |_| {}).await?;
    let staging = bin_dir.join(format!("{stem}.part"));
    let (target, stem) = (folder.clone(), stem.to_string());
    // The lock goes with the unpack: a call dropped meanwhile still unpacks, renames and cleans
    // up before the next call may look at the folder, the staging folder or the archive.
    tokio::task::spawn_blocking(move || {
        let _only_caller = only_caller;
        before_unpack();
        let unpacked = unpack(&archive, &staging).and_then(|()| {
            let inner = staging.join(&stem);
            if !inner.is_dir() {
                return Err(AsrError::Archive(format!("{stem}: no folder named after the asset")));
            }
            std::fs::rename(&inner, &target).map_err(AsrError::from)
        });
        let _ = std::fs::remove_dir_all(&staging);
        let _ = std::fs::remove_file(&archive);
        unpacked
    })
    .await
    .map_err(|error| AsrError::Archive(error.to_string()))??;
    Ok(folder)
}

/// Unpack `archive` into a fresh `into`. Both formats refuse entries that would land outside it.
pub(crate) fn unpack(archive: &Path, into: &Path) -> Result<(), AsrError> {
    // A full disk is no fault of the archive.
    let archive_error = |error: std::io::Error| match is_full(&error) {
        true => AsrError::Io(error),
        false => AsrError::Archive(format!("{}: {error}", archive.display())),
    };
    if into.exists() {
        std::fs::remove_dir_all(into)?;
    }
    std::fs::create_dir_all(into)?;
    let file = std::fs::File::open(archive)?;
    if archive.extension().is_some_and(|ext| ext == "zip") {
        let mut zip = zip::ZipArchive::new(file).map_err(|e| archive_error(e.into()))?;
        zip.extract(into).map_err(|e| archive_error(e.into()))
    } else {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        tar.set_preserve_permissions(true);
        tar.unpack(into).map_err(archive_error)
    }
}
