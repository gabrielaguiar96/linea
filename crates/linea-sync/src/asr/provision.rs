//! The model and the CrispASR binary, downloaded on first use and verified before use: each file is
//! written to `.part`, checked against its pinned sha256 and only then renamed into place.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::{AsrError, Backend};

/// The Cohere Transcribe 2 Nano GGUF (q8_0), pinned to a revision of `cstr/cohere-transcribe-2.0-nano-GGUF`.
pub(crate) const MODEL_FILE: &str = "cohere-transcribe-2-nano-q8_0.gguf";
const MODEL_URL: &str = "https://huggingface.co/cstr/cohere-transcribe-2.0-nano-GGUF/resolve/9a191d6b52e9f34aeb69411cb801c0ec4931f857/cohere-transcribe-2-nano-q8_0.gguf";
const MODEL_SHA256: &str = "190d17c4cc5eb57cea55d4b8dae41ec1c033c6f7e8a7bd1efcd526d0cc4e9037";
/// CrispASR v0.8.57 (commit 328e046), the official release builds.
const CRISPASR_RELEASE: &str = "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.57";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// No overall timeout (the model is 504 MB); a stalled download fails after this long without data.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(60);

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
    download_verified(MODEL_URL, MODEL_SHA256, &model, progress).await
}

/// The CrispASR v0.8.57 binary. Linux and Windows: the release build for `backend`, kept with its
/// folder (the libraries next to it) in `<cache>/bin`. Mac: `$LINEA_CRISPASR_BIN`, always Metal.
pub async fn ensure_crispasr(cache: &Path, backend: Backend) -> Result<PathBuf, AsrError> {
    if cfg!(target_os = "macos") {
        // There is no macOS release build: scripts/macos/build-crispasr.sh makes one (Metal).
        return std::env::var_os("LINEA_CRISPASR_BIN").map(PathBuf::from).filter(|bin| bin.is_file()).ok_or(AsrError::NoMacBinary);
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
/// download) is continued by the next call; a whole file with the wrong hash is discarded. The
/// hash is read back from the disk once this call's writes are synced, not taken from the stream,
/// so the bytes an earlier call left in the part are checked too. What it cannot see is a write
/// still in flight from a dropped earlier call that lands after the check (even after the rename:
/// that call's handle follows the file). Such a write carries the server's bytes for its own
/// offset, the bytes already there; a part with other bytes fails the check of the call that
/// finds them.
pub(crate) async fn download_verified(
    url: &str,
    sha256: &str,
    dest: &Path,
    progress: impl Fn(u8) + Send,
) -> Result<PathBuf, AsrError> {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let part = dest.with_file_name(format!("{name}.part"));
    // A failed download keeps its part for the next call.
    write_part(url, &part, progress).await?;
    let actual = sha256_of(&part).await?;
    if actual != sha256 {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(AsrError::Checksum { name, expected: sha256.to_string(), actual });
    }
    tokio::fs::rename(&part, dest).await?;
    Ok(dest.to_path_buf())
}

/// Stream `url` into `part`, after what an earlier call left there: the server is asked for the
/// rest (`Range: bytes=<part length>-`). By its answer (HTTP semantics, not a retry):
/// - 206 from that byte: the rest is appended;
/// - 416: nothing is left to send, the part is already whole;
/// - 200: the server sent the whole file, which replaces the part;
/// - a 206 that does not start at that byte: the part cannot be continued from this server, so it
///   is deleted and the next call starts over.
async fn write_part(url: &str, part: &Path, progress: impl Fn(u8) + Send) -> Result<(), AsrError> {
    let have = tokio::fs::metadata(part).await.map(|m| m.len()).unwrap_or(0);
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
        return Ok(());
    }
    let mut response = response.error_for_status().map_err(download_error)?;
    let resumed = have > 0 && response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if resumed && range_start(&response) != Some(have) {
        tokio::fs::remove_file(part).await?;
        return Err(AsrError::Download(format!("{url}: the server did not continue from byte {have}")));
    }
    let (mut file, mut done) = if resumed {
        (tokio::fs::OpenOptions::new().append(true).open(part).await?, have)
    } else {
        (tokio::fs::File::create(part).await?, 0)
    };
    let total = response.content_length().filter(|len| *len > 0).map(|len| len + done);
    let mut shown = None;
    while let Some(chunk) = response.chunk().await.map_err(download_error)? {
        file.write_all(&chunk).await?;
        done += chunk.len() as u64;
        if let Some(total) = total {
            let percent = (done.saturating_mul(100) / total).min(100) as u8;
            if shown != Some(percent) {
                shown = Some(percent);
                progress(percent);
            }
        }
    }
    file.flush().await?;
    file.sync_all().await?;
    Ok(())
}

/// The first byte of a 206 answer (`Content-Range: bytes <first>-<last>/<size>`).
fn range_start(response: &reqwest::Response) -> Option<u64> {
    let value = response.headers().get(reqwest::header::CONTENT_RANGE)?.to_str().ok()?;
    value.strip_prefix("bytes ")?.split('-').next()?.trim().parse().ok()
}

/// The sha256 of what `path` holds, read from the disk.
async fn sha256_of(path: &Path) -> Result<String, AsrError> {
    use tokio::io::AsyncReadExt;
    let mut file = tokio::fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&buf[..n]);
    }
}

/// Download and unpack a release archive (`.tar.gz` or `.zip`, holding one folder named after it)
/// into `bin_dir`; the folder appears only once complete. Returns the folder.
pub(crate) async fn install_archive(bin_dir: &Path, url: &str, asset: &str, sha256: &str) -> Result<PathBuf, AsrError> {
    let stem = asset.strip_suffix(".tar.gz").or_else(|| asset.strip_suffix(".zip")).ok_or_else(|| AsrError::Archive(asset.into()))?;
    let folder = bin_dir.join(stem);
    let _only_caller = lock_target(&folder).await;
    // Only a complete unpack is ever renamed to this name.
    if folder.is_dir() {
        return Ok(folder);
    }
    tokio::fs::create_dir_all(bin_dir).await?;
    let archive = download_verified(url, sha256, &bin_dir.join(asset), |_| {}).await?;
    let staging = bin_dir.join(format!("{stem}.part"));
    let (target, stem) = (folder.clone(), stem.to_string());
    tokio::task::spawn_blocking(move || {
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
fn unpack(archive: &Path, into: &Path) -> Result<(), AsrError> {
    let archive_error = |error: &dyn std::fmt::Display| AsrError::Archive(format!("{}: {error}", archive.display()));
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
