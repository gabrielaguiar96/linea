// The gallery's Chrome goes with the run, however the run ends. The Chrome is a stand-in (`CHROME`), so
// nothing is rendered here.
import { expect, test } from "bun:test";
import { chmodSync, existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const alive = (pid: number) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

async function until(condition: () => boolean): Promise<boolean> {
  const deadline = Date.now() + 30_000;
  while (Date.now() < deadline) {
    if (condition()) return true;
    await Bun.sleep(50);
  }
  return condition();
}

/** Starts the gallery over a stand-in Chrome whose answer to a new page is `target`; `pid` is the stand-in's. */
async function gallery(target: string): Promise<{ run: Bun.Subprocess; pid: number }> {
  const dir = mkdtempSync(join(tmpdir(), "gallery-"));
  const pidFile = join(dir, "pid");
  const chrome = join(dir, "chrome");
  writeFileSync(
    chrome,
    `#!${process.execPath}
const profile = process.argv.find((arg) => arg.startsWith("--user-data-dir=")).split("=")[1];
const { port } = Bun.serve({ port: 0, hostname: "127.0.0.1", fetch: () => new Response(${JSON.stringify(target)}) });
const { writeFileSync } = require("node:fs");
writeFileSync(${JSON.stringify(pidFile)}, String(process.pid));
writeFileSync(profile + "/DevToolsActivePort", port + "\\n/devtools/browser/none");
`,
  );
  chmodSync(chrome, 0o755);
  const run = Bun.spawn([process.execPath, join(import.meta.dir, "snapshots.ts"), join(dir, "out")], {
    env: { ...process.env, CHROME: chrome },
    stdout: "ignore",
    stderr: "ignore",
  });
  if (!(await until(() => existsSync(pidFile) && readFileSync(pidFile, "utf8") !== ""))) {
    run.kill("SIGTERM");
    throw new Error("the stand-in Chrome never started");
  }
  return { run, pid: Number(readFileSync(pidFile, "utf8")) };
}

// Windows has no shebang to start the stand-in by; the gallery runs on Linux and the Mac.
test.skipIf(process.platform === "win32")("a gallery that throws, or is told to stop, leaves no Chrome behind", async () => {
  const thrown = await gallery('{"webSocketDebuggerUrl":"not a url"}');
  const stopped = await gallery("not a page yet");
  stopped.run.kill("SIGTERM");
  try {
    expect(await thrown.run.exited).toBe(1);
    expect(await stopped.run.exited).toBe(143);
    expect(await until(() => !alive(thrown.pid) && !alive(stopped.pid))).toBe(true);
  } finally {
    for (const { pid } of [thrown, stopped]) if (alive(pid)) process.kill(pid);
  }
}, 120_000);
