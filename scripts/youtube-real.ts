#!/usr/bin/env bun
// The real-YouTube e2es (tests/e2e/player-youtube.e2e.test.ts; with `--extension`, the browser's extension's,
// tests/e2e/extension-youtube.e2e.test.ts) on a Mac or a Windows machine outside CI,
// from the binaries the `player` workflow built (`youtube-bin-macos`, `youtube-bin-windows`): YouTube
// shows its anti-bot screen to GitHub's machines, so this runs where the IP is residential (plan 5,
// owner's decision 8). It opens the app's window and plays sound: run it only when the machine's owner
// chose to.
//
//   LINEA_ALLOW_WINDOWS=1 bun scripts/youtube-real.ts <run id | youtube-bin-*.tgz> [runtime dir] [--extension]
//
// A run id is downloaded with `gh run download` (from this checkout's repository); a .tgz is used as is.
// The binaries go to a temporary folder, deleted at the end. The runtime dir (default: the OS's temporary
// folder, `linea-e2e-runtime`) keeps the speech model, CrispASR and yt-dlp between runs; the model is
// downloaded once, before the app starts, and timed apart (scripts/run-app.ts). The extension's test opens a browser of its own
// too, muted and with nobody signed in: the one `CHROME` names, else the pinned Chrome for Testing, kept there as well. The test itself comes
// from this checkout: check it is the commit the binaries were built from (printed below).
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const args = process.argv.slice(2);
const extension = args.includes("--extension");
const [source, runtimeArg] = args.filter((arg) => arg !== "--extension");
if (!source) {
  console.error("usage: LINEA_ALLOW_WINDOWS=1 bun scripts/youtube-real.ts <run id | youtube-bin-*.tgz> [runtime dir] [--extension]");
  process.exit(2);
}
if (process.env.LINEA_ALLOW_WINDOWS !== "1") {
  console.error("youtube-real.ts opens the app's window and plays sound: it runs only with LINEA_ALLOW_WINDOWS=1");
  process.exit(2);
}
const os = process.platform === "darwin" ? "macos" : process.platform === "win32" ? "windows" : null;
if (os === null) {
  console.error("on Linux, run the e2e under scripts/headless/run-linux.sh (AGENTS.md)");
  process.exit(2);
}
const root = resolve(import.meta.dir, "..");
const exe = os === "windows" ? ".exe" : "";
const work = mkdtempSync(join(tmpdir(), "linea-youtube-real-"));

function sh(argv: string[], cwd = root): void {
  const out = Bun.spawnSync(argv, { cwd, stdout: "inherit", stderr: "inherit" });
  if (out.exitCode !== 0) throw new Error(`${argv.join(" ")} exited ${out.exitCode}`);
}

let status = 1;
let child: ReturnType<typeof Bun.spawn> | null = null;
/** The extracted binaries go once nothing runs them: after the child (which got the same Ctrl-C and
 *  cleans up its own app) has ended. */
let removing: Promise<void> | null = null;
const removeWork = () =>
  (removing ??= (async () => {
    if (child) await child.exited;
    rmSync(work, { recursive: true, force: true });
  })());
for (const [signal, code] of [["SIGINT", 130], ["SIGTERM", 143]] as const) {
  process.on(signal, () => {
    console.error(`youtube-real.ts: ${signal}; waiting for the run to stop, then deleting ${work}`);
    void removeWork().then(() => process.exit(code));
  });
}
try {
  let tgz = resolve(source);
  if (/^\d+$/.test(source)) {
    sh(["gh", "run", "download", source, "-n", `youtube-bin-${os}`, "-D", work]);
    tgz = join(work, `youtube-bin-${os}.tgz`);
  }
  if (!existsSync(tgz)) throw new Error(`${tgz} not found`);
  const bin = join(work, "bin");
  mkdirSync(bin);
  sh(["tar", "-xzf", tgz, "-C", bin], work);
  // commit.txt: the branch's commit, then the commit built (a pull request's merge with its base).
  const [branch, merge] = existsSync(join(bin, "commit.txt")) ? readFileSync(join(bin, "commit.txt"), "utf8").trim().split("\n") : ["unknown"];
  const head = Bun.spawnSync(["git", "rev-parse", "HEAD"], { cwd: root }).stdout.toString().trim() || "unknown (no git)";
  const same = branch === head ? "" : " (DIFFERENT: the test may not match the app)";
  console.error(`youtube-real.ts: binaries of ${branch}${merge ? ` (built as ${merge})` : ""}; this checkout at ${head}${same}`);

  const runtime = resolve(runtimeArg ?? join(tmpdir(), "linea-e2e-runtime"));
  const env: Record<string, string | undefined> = {
    ...process.env,
    LINEA_E2E: "1",
    LINEA_E2E_YOUTUBE: "1",
    LINEA_SYNC_OFFLINE: "0",
    LINEA_E2E_RUNTIME_DIR: runtime,
    LINEA_APP_BIN: join(bin, `linea${exe}`),
    LINEA_TRANSCRIBE_BIN: join(bin, `transcribe${exe}`),
    LINEA_PROBE_BIN: join(bin, `probe${exe}`),
  };
  // The real sources and the real player: no fake may reach the app.
  for (const fake of ["LINEA_LRCLIB_URL", "LINEA_NETEASE_URL", "LINEA_ITUNES_URL", "LINEA_INNERTUBE_URL", "LINEA_YTMUSIC_URL"]) delete env[fake];
  if (os === "macos") {
    env.LINEA_MEDIAREMOTE_DIR = join(bin, "mra");
    env.LINEA_CRISPASR_BIN = join(bin, "crispasr");
  }
  // One the caller names is used as it is: a Windows machine may have no `sh` for the script that downloads the pinned one.
  if (extension && !env.CHROME) {
    const got = Bun.spawnSync(["sh", "scripts/extension/chrome-for-testing.sh", join(runtime, "chrome")], { cwd: root, stderr: "inherit" });
    if (got.exitCode !== 0) throw new Error("no Chrome for Testing");
    env.CHROME = got.stdout.toString().trim().split("\n").at(-1);
  }
  const suite = extension ? "extension" : "player";
  child = Bun.spawn(["bun", "scripts/run-app.ts", "bun", "test", `tests/e2e/${suite}-youtube.e2e.test.ts`], { cwd: root, env, stdin: "inherit", stdout: "inherit", stderr: "inherit" });
  status = await child.exited;
} catch (error) {
  console.error(`youtube-real.ts: ${error instanceof Error ? error.message : error}`);
} finally {
  await removeWork();
}
process.exit(status);
