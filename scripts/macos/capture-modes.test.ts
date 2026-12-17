// scripts/macos/capture-modes.sh opens the app's window and captures the screen, so it refuses to start
// outside CI unless a person sets LINEA_ALLOW_WINDOWS=1 (AGENTS.md, rule 4). Here it runs from an empty
// directory with every program it starts (bun, curl, screencapture) replaced by a stand-in that only
// leaves a mark, so nothing opens whatever the script does.
import { describe, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const SCRIPT = join(import.meta.dir, "capture-modes.sh");
// A POSIX shell script with POSIX stand-ins: Windows has neither.
const posix = process.platform !== "win32";
if (!posix) console.log("SKIP capture-modes.sh tests: not on Windows");

describe("capture-modes.sh", () => {
  test.skipIf(!posix)("without CI=true or LINEA_ALLOW_WINDOWS=1 it refuses before starting anything", () => {
    const dir = mkdtempSync(join(tmpdir(), "capture-modes-"));
    const stubs = join(dir, "stubs");
    const mark = join(dir, "started");
    Bun.spawnSync(["mkdir", stubs]);
    for (const tool of ["bun", "curl", "screencapture"]) {
      writeFileSync(join(stubs, tool), `#!/bin/sh\necho ${tool} >> "${mark}"\nexit 1\n`);
      chmodSync(join(stubs, tool), 0o755);
    }
    const env: Record<string, string> = { PATH: `${stubs}:/usr/bin:/bin`, HOME: dir };
    const run = Bun.spawnSync(["sh", SCRIPT, join(dir, "shots")], { cwd: dir, env, timeout: 5000 });
    expect(run.exitCode).toBe(2);
    expect(run.stderr.toString()).toContain("runs in CI (CI=true) or with LINEA_ALLOW_WINDOWS=1");
    expect(existsSync(mark)).toBe(false);
    expect(existsSync(join(dir, "shots"))).toBe(false);
  });

  // The headless run (`LINEA_HEADLESS=1`, set by run-linux.sh with its own Xvfb's `XVFB_DISPLAY`): the same
  // stand-ins, plus a `uname` and a `sleep` that return at once.
  function headless(env: Record<string, string>, uname: string) {
    const dir = mkdtempSync(join(tmpdir(), "capture-modes-"));
    const stubs = join(dir, "stubs");
    const mark = join(dir, "started");
    Bun.spawnSync(["mkdir", stubs]);
    for (const tool of ["bun", "curl", "screencapture", "ffmpeg"]) {
      writeFileSync(join(stubs, tool), `#!/bin/sh\necho ${tool} >> "${mark}"\nexit 1\n`);
      chmodSync(join(stubs, tool), 0o755);
    }
    writeFileSync(join(stubs, "uname"), `#!/bin/sh\necho ${uname}\n`);
    writeFileSync(join(stubs, "sleep"), "#!/bin/sh\nexit 0\n");
    for (const tool of ["uname", "sleep"]) chmodSync(join(stubs, tool), 0o755);
    const run = Bun.spawnSync(["sh", SCRIPT, join(dir, "shots")], { cwd: dir, env: { PATH: `${stubs}:/usr/bin:/bin`, HOME: dir, ...env }, timeout: 5000 });
    return { run, mark };
  }
  const REFUSAL = "runs in CI (CI=true) or with LINEA_ALLOW_WINDOWS=1";

  test.skipIf(!posix)("headless_on_a_mac_refuses", () => {
    const { run, mark } = headless({ LINEA_HEADLESS: "1", DISPLAY: ":9", XVFB_DISPLAY: ":9" }, "Darwin");
    expect(run.exitCode).toBe(2);
    expect(run.stderr.toString()).toContain(REFUSAL);
    expect(existsSync(mark)).toBe(false);
  });

  test.skipIf(!posix)("headless_without_a_display_refuses", () => {
    const { run, mark } = headless({ LINEA_HEADLESS: "1" }, "Linux");
    expect(run.exitCode).toBe(2);
    expect(run.stderr.toString()).toContain(REFUSAL);
    expect(existsSync(mark)).toBe(false);
  });

  test.skipIf(!posix)("headless_on_a_real_display_refuses", () => {
    const extras: Record<string, string>[] = [{}, { XVFB_DISPLAY: ":9" }];
    for (const extra of extras) {
      const { run, mark } = headless({ LINEA_HEADLESS: "1", DISPLAY: ":0", ...extra }, "Linux");
      expect(run.exitCode).toBe(2);
      expect(run.stderr.toString()).toContain(REFUSAL);
      expect(existsSync(mark)).toBe(false);
    }
  });

  test.skipIf(!posix)("headless_on_linux_with_a_display_starts", () => {
    const { run, mark } = headless({ LINEA_HEADLESS: "1", DISPLAY: ":9", XVFB_DISPLAY: ":9" }, "Linux");
    expect(run.exitCode).toBe(3);
    expect(run.stdout.toString()).toContain("the lyrics fake did not start");
    expect(existsSync(mark)).toBe(true);
  });
});
