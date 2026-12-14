#!/usr/bin/env bun
// Runs a command against the Linea test build on macOS or Windows, as scripts/headless/run-linux.sh
// does on Linux: the app (target/debug/linea, built with `--features control,tauri/custom-protocol`)
// starts with a fresh cache and config and LINEA_SYNC_OFFLINE=1, the control CLI is waited for, the
// command runs, and the app is stopped and its cache and config deleted.
//
//   LINEA_ALLOW_WINDOWS=1 bun scripts/run-app.ts bun test tests/e2e/player.e2e.test.ts
//
// The app opens a real window (macOS and Windows have no virtual display here), so this refuses to run
// without LINEA_ALLOW_WINDOWS=1: only CI machines set it, never a developer's desktop (AGENTS.md,
// rule 4). On Linux, use run-linux.sh (Xvfb, no audio).
// Env: LINEA_CONTROL_PORT (default 47900); LINEA_LRCLIB_URL, LINEA_NETEASE_URL, LINEA_INNERTUBE_URL,
// LINEA_DATA_API_URL and LINEA_YT_FAKE reach the app as given. The command gets LINEA_APP_PID,
// LINEA_CACHE_DIR and LINEA_CONFIG_DIR.
import { mkdtempSync, openSync, readFileSync, rmSync, closeSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const command = process.argv.slice(2);
if (process.env.LINEA_ALLOW_WINDOWS !== "1") {
  console.error("run-app.ts opens the app's window: it runs only with LINEA_ALLOW_WINDOWS=1 (CI machines), never on a developer's desktop");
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
const app = join(root, "target", "debug", process.platform === "win32" ? "linea.exe" : "linea");
if (!(await Bun.file(app).exists())) {
  console.error(`missing ${app} (cargo build -p linea --features control,tauri/custom-protocol)`);
  process.exit(2);
}
const port = process.env.LINEA_CONTROL_PORT ?? "47900";
const cache = mkdtempSync(join(tmpdir(), "linea-cache-"));
const config = mkdtempSync(join(tmpdir(), "linea-config-"));
const log = join(cache, "app.log");
const env = { ...process.env, LINEA_CONTROL_PORT: port, LINEA_CACHE_DIR: cache, LINEA_CONFIG_DIR: config, LINEA_SYNC_OFFLINE: "1" };

const logFd = openSync(log, "a");
const child = Bun.spawn([app], { cwd: root, env, stdin: "ignore", stdout: logFd, stderr: logFd });

function tail(): string {
  try {
    return readFileSync(log, "utf8").split("\n").slice(-40).join("\n");
  } catch {
    return "(no app.log)";
  }
}

/** Gone: Bun sets `exitCode` on a normal exit and `signalCode` (with `exitCode` null) on a signal's. */
const gone = () => child.exitCode !== null || child.signalCode !== null;

async function stop(): Promise<void> {
  child.kill();
  await Promise.race([child.exited, Bun.sleep(10_000)]);
  if (!gone()) {
    console.error("run-app.ts: the app did not stop within 10 s of SIGTERM; SIGKILL");
    child.kill(9);
    await Promise.race([child.exited, Bun.sleep(5_000)]);
  }
  console.error(`run-app.ts: app stopped (exitCode ${child.exitCode}, signalCode ${child.signalCode})`);
  closeSync(logFd);
}

/** Who answers the control port: this run's own child (the state's `control.pid`), another app, or nobody. */
async function answering(): Promise<"own" | "other" | "none"> {
  try {
    const response = await fetch(`http://127.0.0.1:${port}/__linea_control/state`);
    if (!response.ok) return "none";
    const body = (await response.json()) as { control?: { pid?: number } };
    return body.control?.pid === child.pid ? "own" : "other";
  } catch {
    return "none";
  }
}

let status = 3;
try {
  // The control CLI answers once the app is up, and it must be this run's app: an older instance
  // still on the port would otherwise be the one tested.
  let who: "own" | "other" | "none" = "none";
  for (let tries = 0; tries < 120 && who === "none" && !gone(); tries += 1) {
    who = await answering();
    if (who === "none") await Bun.sleep(500);
  }
  if (who === "other") {
    console.error(`run-app.ts: another app answers on port ${port}, not this run's (pid ${child.pid})`);
  } else if (who !== "own") {
    console.error(`app did not start; app.log, last 40 lines:\n${tail()}`);
  } else {
    console.error(`run-app.ts: the app answering on port ${port} is this run's own (pid ${child.pid})`);
    const run = Bun.spawn(command, { cwd: root, env: { ...env, LINEA_APP_PID: String(child.pid) }, stdin: "inherit", stdout: "inherit", stderr: "inherit" });
    status = await run.exited;
    if (status !== 0) console.error(`run-app.ts: exit ${status}; app.log, last 40 lines:\n${tail()}`);
  }
} finally {
  await stop();
  // The app is gone before its cache and config are.
  for (const dir of [cache, config]) {
    try {
      rmSync(dir, { recursive: true, force: true });
    } catch (error) {
      console.error(`run-app.ts: ${dir} not deleted: ${error}`);
    }
  }
}
process.exit(status);
