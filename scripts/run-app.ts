#!/usr/bin/env bun
// Runs a command against the Linea test build on macOS or Windows, as scripts/headless/run-linux.sh
// does on Linux: the app (target/debug/linea, built with `--features control,tauri/custom-protocol`)
// starts with a fresh cache and config and LINEA_SYNC_OFFLINE=1, the control CLI is waited for, the
// command runs, and the app is stopped and its cache and config deleted.
//
//   LINEA_ALLOW_WINDOWS=1 bun scripts/run-app.ts bun test tests/e2e/player.e2e.test.ts
//
// The app opens a real window (macOS and Windows have no virtual display here), so this refuses to run
// without LINEA_ALLOW_WINDOWS=1 (AGENTS.md, rule 4): the CI machines set it, and a person sets it
// only to run the real-YouTube e2e on their own machine, knowingly (scripts/youtube-real.ts). On
// Linux, use run-linux.sh (Xvfb, no audio).
//
//   LINEA_BACKGROUND=1 bun scripts/run-app.ts bun test tests/e2e/player.e2e.test.ts
//
// On a Mac someone is using, LINEA_BACKGROUND=1 needs no such permission: the control build runs out of sight
// (src-tauri/src/control/background.rs: transparent, never the active app, never the person's mouse), with
// a local page (LINEA_YTMUSIC_URL: no sound) and no system player, and scripts/macos/watch-app.m watches the
// whole run. Seen or in front even once, or with the watch itself dead, the app and the command are killed at once
// and the run fails with exit 4.
// Env: LINEA_CONTROL_PORT (default 17900); LINEA_LRCLIB_URL, LINEA_NETEASE_URL, LINEA_INNERTUBE_URL
// and LINEA_YTMUSIC_URL reach the app as given; LINEA_ITUNES_URL (the covers) too, and
// it defaults to LINEA_LRCLIB_URL, whose fake answers the cover searches as well. The command gets LINEA_APP_PID,
// LINEA_CACHE_DIR, LINEA_CONFIG_DIR and LINEA_APP_BIN (the whole path, whatever was given); all it started ends with it.
// LINEA_APP_BIN runs that binary instead of target/debug/linea (a CI artifact on a machine outside CI).
// The app's whole log goes to target/e2e-logs/ when the run fails, or is stopped, and with LINEA_KEEP_LOG=1 always.
// LINEA_SYNC_OFFLINE: 1 (the default) or 0, which only the real-YouTube e2e passes (the sync downloads
// the video's own audio with yt-dlp); any other value is refused.
// LINEA_E2E_RUNTIME_DIR=<dir> keeps the speech model, CrispASR and yt-dlp there, as run-linux.sh does:
// before the app starts, the `transcribe` example (LINEA_TRANSCRIBE_BIN, default
// target/debug/examples/transcribe) provisions the model and the server there, timed apart, and the
// dir's models/ and bin/ are linked into the fresh cache. On the Mac, CrispASR is LINEA_CRISPASR_BIN.
import { closeSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, rmdirSync, rmSync, symlinkSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { killAll, startWatch } from "./macos/watch";
import { webviewsEnd } from "./windows/webviews";

const command = process.argv.slice(2);
const background = process.env.LINEA_BACKGROUND !== undefined;
if (background && (process.env.LINEA_BACKGROUND !== "1" || process.platform !== "darwin")) {
  console.error("LINEA_BACKGROUND must be 1 or unset, and runs only on macOS");
  process.exit(2);
}
if (background && process.env.LINEA_SYNC_OFFLINE === "0") {
  console.error("LINEA_BACKGROUND=1 never reaches YouTube nor plays a sound: LINEA_SYNC_OFFLINE=0 is refused");
  process.exit(2);
}
const ytmusic = process.env.LINEA_YTMUSIC_URL || null;
if (background && ytmusic !== null && !/^http:\/\/127\.0\.0\.1:\d+\/?$/.test(ytmusic)) {
  console.error(`LINEA_BACKGROUND=1 never reaches YouTube: LINEA_YTMUSIC_URL must be a local fake (got ${ytmusic})`);
  process.exit(2);
}
if (background && process.env.LINEA_YTMUSIC_STORED) {
  console.error("LINEA_BACKGROUND=1 leaves nothing on the Mac: LINEA_YTMUSIC_STORED is refused");
  process.exit(2);
}
if (!background && process.env.LINEA_ALLOW_WINDOWS !== "1") {
  console.error("run-app.ts opens the app's window: it runs only with LINEA_ALLOW_WINDOWS=1 (the CI machines, or a person running the real-YouTube e2e knowingly), or on macOS out of sight with LINEA_BACKGROUND=1");
  process.exit(2);
}
if (process.platform === "linux") {
  console.error("on Linux, use scripts/headless/run-linux.sh (Xvfb, no audio)");
  process.exit(2);
}
if (command.length === 0) {
  console.error("usage: LINEA_ALLOW_WINDOWS=1 bun scripts/run-app.ts <command> [args...]");
  process.exit(2);
}

const root = resolve(import.meta.dir, "..");
const exe = process.platform === "win32" ? ".exe" : "";
const app = process.env.LINEA_APP_BIN ? resolve(process.env.LINEA_APP_BIN) : join(root, "target", "debug", `linea${exe}`);
if (!(await Bun.file(app).exists())) {
  console.error(`missing ${app} (cargo build -p linea --features control,tauri/custom-protocol)`);
  process.exit(2);
}
// Built without `control`, or before the background run existed, it would open a window for all to see.
if (background && !readFileSync(app).includes("LINEA_BACKGROUND")) {
  console.error(`${app} does not know LINEA_BACKGROUND: build it again (cargo build -p linea --features control,tauri/custom-protocol)`);
  process.exit(2);
}
const offline = process.env.LINEA_SYNC_OFFLINE ?? "1";
if (offline !== "0" && offline !== "1") {
  console.error(`LINEA_SYNC_OFFLINE must be 0 or 1 (got ${offline})`);
  process.exit(2);
}
const runtime = process.env.LINEA_E2E_RUNTIME_DIR ? resolve(process.env.LINEA_E2E_RUNTIME_DIR) : null;
if (runtime !== null) provision(runtime);

/** 3 s of silence, 16 kHz mono 16-bit: enough to start the speech server once. */
function silentWav(seconds: number): Uint8Array {
  const rate = 16_000;
  const data = rate * seconds * 2;
  const wav = new Uint8Array(44 + data);
  const view = new DataView(wav.buffer);
  const text = (at: number, value: string) => [...value].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  text(0, "RIFF");
  view.setUint32(4, 36 + data, true);
  text(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  text(36, "data");
  view.setUint32(40, data, true);
  return wav;
}

/** The model and the speech server in `dir`, as the app would get them on first use, timed apart
 *  from the e2e (the provision-sync-runtime.sh of run-linux.sh). */
function provision(dir: string): void {
  const transcribe = process.env.LINEA_TRANSCRIBE_BIN ? resolve(process.env.LINEA_TRANSCRIBE_BIN) : join(root, "target", "debug", "examples", `transcribe${exe}`);
  if (!existsSync(transcribe)) {
    console.error(`missing ${transcribe} (cargo build -p linea-sync --example transcribe)`);
    process.exit(2);
  }
  mkdirSync(join(dir, "models"), { recursive: true });
  mkdirSync(join(dir, "bin"), { recursive: true });
  const work = mkdtempSync(join(tmpdir(), "linea-provision-"));
  const started = Date.now();
  let out: ReturnType<typeof Bun.spawnSync>;
  try {
    const wav = join(work, "silence.wav");
    writeFileSync(wav, silentWav(3));
    out = Bun.spawnSync([transcribe, wav, "en"], { env: { ...process.env, LINEA_CACHE_DIR: dir }, stdout: "pipe", stderr: "pipe" });
  } finally {
    // Before any exit: process.exit() inside the try would skip this.
    rmSync(work, { recursive: true, force: true });
  }
  if (out.exitCode !== 0) {
    console.error(`the speech runtime could not be provisioned; log:\n${(out.stderr ?? "").toString().split("\n").slice(-30).join("\n")}`);
    process.exit(3);
  }
  const backend = existsSync(join(dir, "models", "backend.json")) ? readFileSync(join(dir, "models", "backend.json"), "utf8").trim() : "none (Mac build)";
  console.error(`run-app.ts: sync runtime ready in ${Date.now() - started} ms (${backend})`);
}

/** The app, once it is started, and the command under test, once it runs. */
let child: ReturnType<typeof Bun.spawn> | null = null;
let run: ReturnType<typeof Bun.spawn> | null = null;
/** `signal` to the command and everything it started: they are one process group of their own, there even after the
 *  command itself ended (`sh -c 'app &'`). Windows has no groups: the command alone. */
function signalRun(signal: "SIGTERM" | "SIGKILL"): void {
  if (run === null) return;
  if (process.platform === "win32") return run.kill(signal);
  try {
    process.kill(-run.pid, signal);
  } catch {
    // Nothing left of it.
  }
}
/** A background run nobody watches any more, or that was seen: everything of it ends now. The command first, so
 *  that it starts no app after this one. */
function endNow(): void {
  signalRun("SIGKILL");
  child?.kill(9);
  killAll(app);
}
/** A background run's watch, looking before the app starts and until it is gone. */
const watch = background ? await startWatch(app, endNow) : null;
/** The background run may go on: its watch is alive and has seen nothing. */
const unseen = () => watch === null || watch.seen() === null;
if (background && watch === null) {
  console.error("run-app.ts: the watch did not start, so the app is not opened");
  process.exit(2);
}
// Nothing awaits from here to the app's start, so a watch that dies after this finds the app to end.
if (!unseen()) {
  console.error(`run-app.ts: the app is not opened: ${watch?.seen()}`);
  process.exit(4);
}

const port = process.env.LINEA_CONTROL_PORT ?? "17900";
const cache = mkdtempSync(join(tmpdir(), "linea-cache-"));
const config = mkdtempSync(join(tmpdir(), "linea-config-"));
// The first opening was seen (`src/onboarding/`): every suite but its own starts on the app's own screens.
writeFileSync(join(config, "settings.json"), JSON.stringify({ onboarded: true }));
/** The runtime dir's models/ and bin/ in the fresh cache: links (junctions on Windows, which need no
 *  privilege), removed as links before the cache goes, so the runtime dir is never descended into. */
const links = runtime === null ? [] : ["models", "bin"].map((name) => join(cache, name));
for (const link of links) symlinkSync(join(runtime!, link.slice(cache.length + 1)), link, process.platform === "win32" ? "junction" : "dir");
const log = join(cache, "app.log");
/** The covers: the lyrics fake is the iTunes too (tests/media/lrclib-fake.ts), unless told otherwise. */
const itunes = process.env.LINEA_ITUNES_URL ?? process.env.LINEA_LRCLIB_URL;
const env: Record<string, string | undefined> = { ...process.env, LINEA_CONTROL_PORT: port, LINEA_CACHE_DIR: cache, LINEA_CONFIG_DIR: config, LINEA_SYNC_OFFLINE: offline, ...(itunes ? { LINEA_ITUNES_URL: itunes } : {}) };
// Linea opens on its Home, and the page that fills it is the real YouTube Music unless another is named. Only the
// real-YouTube e2e goes there: a run that names none gets an address where nothing answers.
if (offline === "1" && ytmusic === null) env.LINEA_YTMUSIC_URL = "http://127.0.0.1:17999";
if (background) {
  // The system source would steer what the person is listening to.
  delete env.LINEA_MEDIAREMOTE_DIR;
}


const logFd = openSync(log, "a");
// On Windows, one folder for all of the app's webviews, as a person's app has: the page's (src-tauri/src/ytmusic/storage.rs).
// WebView2 has a process for each folder, which ends with its last webview. In a folder without Linea's own page, signing in
// closes both that are there, and the page that opens next can come before the account's cookie is on the disk (measured: 9
// of 25). Not the command's: an app that a suite opens has a config of its own.
const webviews = process.platform === "win32" ? { WEBVIEW2_USER_DATA_FOLDER: join(config, "youtube-music-page") } : {};
const started = Bun.spawn([app], { cwd: root, env: { ...env, ...webviews }, stdin: "ignore", stdout: logFd, stderr: logFd });
child = started;

function tail(): string {
  try {
    return readFileSync(log, "utf8").split("\n").slice(-40).join("\n");
  } catch {
    return "(no app.log)";
  }
}

function keepLog() {
  const kept = join(root, "target", "e2e-logs", `app-${port}-${process.pid}.log`);
  try {
    mkdirSync(join(root, "target", "e2e-logs"), { recursive: true });
    copyFileSync(log, kept);
    console.error(`run-app.ts: the app's log is kept in ${kept}`);
  } catch (error) {
    console.error(`run-app.ts: the app's log is not kept: ${error}`);
  }
}

/** Gone: Bun sets `exitCode` on a normal exit and `signalCode` (with `exitCode` null) on a signal's. */
const gone = () => started.exitCode !== null || started.signalCode !== null;

async function stop(): Promise<void> {
  started.kill();
  await Promise.race([started.exited, Bun.sleep(10_000)]);
  if (!gone()) {
    console.error("run-app.ts: the app did not stop within 10 s of SIGTERM; SIGKILL");
    started.kill(9);
    await Promise.race([started.exited, Bun.sleep(5_000)]);
  }
  console.error(`run-app.ts: app stopped (exitCode ${started.exitCode}, signalCode ${started.signalCode})`);
  closeSync(logFd);
}

/** Who answers the control port: this run's own child (the state's `control.pid`), another app, or nobody. */
async function answering(): Promise<"own" | "other" | "none"> {
  try {
    const response = await fetch(`http://127.0.0.1:${port}/__linea_control/state`);
    if (!response.ok) return "none";
    const body = (await response.json()) as { control?: { pid?: number } };
    return body.control?.pid === started.pid ? "own" : "other";
  } catch {
    return "none";
  }
}

/** The window is on screen, with its first screen decided (`src-tauri/src/opening.rs`). */
async function opened(): Promise<boolean> {
  try {
    const response = await fetch(`http://127.0.0.1:${port}/__linea_control/window`);
    return response.ok && ((await response.json()) as { visible?: boolean }).visible === true;
  } catch {
    return false;
  }
}

let status = 3;
/** Stop the app, then delete its cache and config: once, from the end of the run or from a signal. */
let cleaning: Promise<void> | null = null;
function cleanup(): Promise<void> {
  cleaning ??= (async () => {
    // The command first: with the app and its watch gone it could still start an app of its own.
    if (run !== null) {
      if (run.exitCode === null && run.signalCode === null) {
        signalRun("SIGTERM");
        await Promise.race([run.exited, Bun.sleep(5_000)]);
      }
      signalRun("SIGKILL");
    }
    await stop();
    if (background) killAll(app);
    await watch?.end();
    if (status !== 0 || process.env.LINEA_KEEP_LOG === "1" || (watch?.seen() ?? null) !== null) keepLog();
    // The app is gone before its cache and config are; the runtime links go first, as links.
    let linked = false;
    for (const link of links) {
      try {
        if (process.platform === "win32") rmdirSync(link);
        else unlinkSync(link);
      } catch (error) {
        linked = linked || existsSync(link);
        console.error(`run-app.ts: ${link} not unlinked: ${error}`);
      }
    }
    // The page's processes let go of their files in the config a moment after the app.
    if (process.platform === "win32") console.error(`run-app.ts: the config's WebView2 processes: ${await webviewsEnd(basename(config))}`);
    // A link still there would take the runtime dir with the cache: the cache stays instead.
    for (const dir of linked ? [config] : [cache, config]) {
      try {
        rmSync(dir, { recursive: true, force: true });
      } catch (error) {
        console.error(`run-app.ts: ${dir} not deleted: ${error}`);
      }
    }
  })();
  return cleaning;
}
// Ctrl-C (or a kill) still stops the app and deletes what this run made.
for (const [signal, code] of [["SIGINT", 130], ["SIGTERM", 143], ["SIGHUP", 129]] as const) {
  process.on(signal, () => {
    console.error(`run-app.ts: ${signal}; stopping the app and deleting its cache and config`);
    void cleanup().then(() => process.exit(code));
  });
}

try {
  // The control CLI answers once the app is up, and it must be this run's app: an older instance
  // still on the port would otherwise be the one tested.
  let who: "own" | "other" | "none" = "none";
  for (let tries = 0; tries < 120 && who === "none" && !gone() && unseen(); tries += 1) {
    who = await answering();
    if (who === "none") await Bun.sleep(500);
  }
  // The command meets an open window.
  let open = false;
  for (let tries = 0; tries < 300 && who === "own" && !open && !gone() && unseen(); tries += 1) {
    open = await opened();
    if (!open) await Bun.sleep(100);
  }
  if (!unseen() || cleaning !== null) {
    // Said below, or by the signal: no command runs.
  } else if (who === "other") {
    console.error(`run-app.ts: another app answers on port ${port}, not this run's (pid ${started.pid})`);
  } else if (who !== "own") {
    console.error(`app did not start; app.log, last 40 lines:\n${tail()}`);
  } else if (!open) {
    console.error(`the app never showed its window; app.log, last 40 lines:\n${tail()}`);
  } else {
    console.error(`run-app.ts: the app answering on port ${port} is this run's own (pid ${started.pid})`);
    run = Bun.spawn(command, { cwd: root, env: { ...env, LINEA_APP_PID: String(started.pid), LINEA_APP_BIN: app }, detached: process.platform !== "win32", stdin: "inherit", stdout: "inherit", stderr: "inherit" });
    status = await run.exited;
    if (status !== 0) console.error(`run-app.ts: exit ${status}; app.log, last 40 lines:\n${tail()}`);
  }
} finally {
  await cleanup();
}
const seen = watch?.seen() ?? null;
if (seen !== null) {
  console.error(`run-app.ts: the background run did not stay out of sight: ${seen}`);
  status = 4;
}
process.exit(status);
