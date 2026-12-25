//! Qwen, on a resident `llama-server` (`linea_runtime::server`): one conversation at a time, answers held to a JSON schema.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use linea_runtime::backend::load_or_choose;
use linea_runtime::server::{startup_log, Program, Resident, Said, ServerError, Turn};
use linea_runtime::system::{check_windows_dlls, vulkan_loader_present};
use linea_runtime::{Accelerator, Backend};

use crate::prompt::{parse_answer, qwen_request};
use crate::provision::{ensure_llama, Pins};
use crate::{Done, Target, TranslateError};

/// What llama.cpp's Windows builds load and do not ship (their OpenMP comes with them): the Visual C++ redistributable,
/// which the installer puts there. The Vulkan one also loads the loader, which is only started where it is.
const WINDOWS_RUNTIME_DLLS: [&str; 3] = ["MSVCP140.dll", "VCRUNTIME140.dll", "VCRUNTIME140_1.dll"];
/// A start reads 2.4 GB, from a disk that may be slow.
const READY_WITHIN: Duration = Duration::from_secs(180);
/// Listing the devices loads no model.
const DEVICES_WITHIN: Duration = Duration::from_secs(60);
/// One line takes some 6 s on a CPU; a request this slow means the server is stuck.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);
/// The model's own context (256 K) would take GB. This holds the instructions, the batches kept and one more.
const CONTEXT: &str = "4096";
/// Threads for the CPU work, as many as the speech server's; never more than the machine has.
const MAX_THREADS: usize = 6;
/// In the names of the server's threads.
const NAME: &str = "linea-translate";

/// Windows: `WindowsRuntimeMissing` with the DLLs the server needs and the system lacks. Other systems: nothing to check.
pub(crate) fn check_windows_runtime() -> Result<(), TranslateError> {
    check_windows_dlls(&WINDOWS_RUNTIME_DLLS).map_err(TranslateError::WindowsRuntimeMissing)
}

impl From<ServerError> for TranslateError {
    fn from(error: ServerError) -> Self {
        match error {
            ServerError::Io(error) => Self::Start(error.to_string()),
            ServerError::NotReady(why) => Self::Start(why),
        }
    }
}

/// The libraries that llama.cpp's Linux builds load, do not ship and a desktop may not have (OpenMP's and OpenSSL's), where
/// the AppImage has them: beside the app at `exe`, in a folder with nothing else, so that the graphics driver, which the server
/// loads too, is given none of the AppImage's. The `.deb` asks for their packages, and has no such folder.
fn bundled_libraries(exe: &Path) -> Option<PathBuf> {
    let folder = exe.parent()?.parent()?.join("lib/Linea/translator");
    folder.is_dir().then_some(folder)
}

/// The program at `bin`, with the libraries it needs.
fn llama(bin: &Path) -> Command {
    let mut command = Command::new(bin);
    let bundled = std::env::current_exe().ok().filter(|_| cfg!(target_os = "linux")).and_then(|exe| bundled_libraries(&exe));
    if let Some(folder) = bundled {
        command.env("LD_LIBRARY_PATH", folder);
    }
    command
}

fn server_command(bin: &Path, model: &Path, port: u16) -> Command {
    let threads = std::thread::available_parallelism().map_or(MAX_THREADS, |n| n.get().min(MAX_THREADS));
    let mut command = llama(bin);
    command.args(["--host", "127.0.0.1", "--port", &port.to_string(), "-m"]).arg(model);
    command.args(["-c", CONTEXT, "--parallel", "1", "-t", &threads.to_string()]);
    // No copies of past conversations in memory (8 GB of them by default), no web page, nothing from the network.
    command.args(["--cache-ram", "0", "--no-ui", "--offline"]);
    // Read, and not mapped: a CPU keeps the weights in an order of its own, and a graphics card in its memory, so the file's
    // pages would be there a second time. The Mac's GPU uses the pages themselves.
    if !cfg!(target_os = "macos") {
        command.args(["--load-mode", "none"]);
    }
    command
}

pub(crate) struct LlamaServer {
    server: Resident,
    pub(crate) on_gpu: bool,
}

impl LlamaServer {
    /// The server for this machine, downloaded first when missing. Linux and Windows: the build that the speech server's
    /// rule chooses, once for both. Mac: always Metal.
    pub(crate) async fn start_for_machine(cache: &Path, pins: &Pins, model: PathBuf) -> Result<Self, TranslateError> {
        check_windows_runtime()?;
        let backend = if cfg!(target_os = "macos") {
            Backend::Cpu // Not looked at: there is one build.
        } else {
            load_or_choose(&cache.join("models"), vulkan_loader_present(), || async {
                let mut devices = llama(&ensure_llama(cache, pins, Backend::Vulkan).await?);
                devices.arg("--list-devices");
                Ok::<_, TranslateError>(startup_log(NAME, devices, Said::Stdout, DEVICES_WITHIN, |_| false).await?)
            })
            .await?
        };
        let bin = ensure_llama(cache, pins, backend).await?;
        Self::start(bin, model, cfg!(target_os = "macos") || backend == Backend::Vulkan, Accelerator::global()).await
    }

    pub(crate) async fn start(bin: PathBuf, model: PathBuf, on_gpu: bool, accelerator: &'static Accelerator) -> Result<Self, TranslateError> {
        let program = Program {
            name: NAME,
            command: Box::new(move |port| server_command(&bin, &model, port)),
            ready_within: READY_WITHIN,
            failed: |why, tail| tracing::warn!(why, %tail, "the translator failed; it will restart"),
            accelerator,
            turn: Turn::Batch,
        };
        Ok(Self { server: Resident::start(program).await?, on_gpu })
    }

    pub(crate) async fn log_tail(&self) -> String {
        self.server.log_tail().await
    }

    pub(crate) async fn translate(&self, source: &str, target: Target, lines: &[String], before: &[Done]) -> Result<Vec<Option<String>>, TranslateError> {
        let body = qwen_request(source, target, lines, before);
        let send = |client: reqwest::Client, port| async move {
            let url = format!("http://127.0.0.1:{port}/v1/chat/completions");
            let answer = client.post(url).json(&body).timeout(REQUEST_TIMEOUT).send().await?;
            // A request it refuses is no reason to load the model again.
            Ok((answer.status(), answer.text().await?))
        };
        let (status, answer) = self.server.request(send).await.map_err(TranslateError::Batch)?;
        if !status.is_success() {
            return Err(TranslateError::Batch(format!("{status}: {answer}")));
        }
        Ok(parse_answer(lines.len(), &answer))
    }
}
