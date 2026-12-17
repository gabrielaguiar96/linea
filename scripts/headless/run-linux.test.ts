// run-linux.sh with LINEA_HEADLESS_ONLY=1 prepares the Xvfb, the D-Bus session and the environment and runs
// the command without starting the app (capture-modes.sh starts its own, after its fakes). Here every program
// it starts is a stand-in on the PATH, so no display and no app exist whatever the script does. Linux only:
// xvfb.sh reads /proc.
import { describe, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const SCRIPT = join(import.meta.dir, "run-linux.sh");

describe("run-linux.sh", () => {
  test.skipIf(process.platform !== "linux")("headless_only_runs_the_command_without_the_app", () => {
    const dir = mkdtempSync(join(tmpdir(), "run-linux-"));
    const stubs = join(dir, "stubs");
    const mark = join(dir, "app-started");
    mkdirSync(stubs);
    const stub = (name: string, body: string) => {
      writeFileSync(join(stubs, name), `#!/bin/sh\n${body}\n`);
      chmodSync(join(stubs, name), 0o755);
    };
    // The Xvfb writes a display number to the -displayfd descriptor (fd 3) and waits.
    stub("Xvfb", "echo 97 >&3\nexec sleep 30");
    // dbus-run-session: drop the arguments up to `--`, then run what follows.
    stub("dbus-run-session", 'while [ "$1" != "--" ]; do shift; done\nshift\nexec "$@"');
    stub("app", `echo started >> "${mark}"`);
    const run = Bun.spawnSync(["sh", SCRIPT, 'echo "ran:$LINEA_HEADLESS:$XVFB_DISPLAY:$DISPLAY"'], {
      cwd: dir,
      env: { PATH: `${stubs}:/usr/bin:/bin`, HOME: dir, LINEA_HEADLESS_ONLY: "1", LINEA_APP_BIN: join(stubs, "app") },
      timeout: 20_000,
    });
    try {
      expect(run.stderr.toString()).toBe("");
      expect(run.stdout.toString().trim()).toBe("ran:1::97::97");
      expect(run.exitCode).toBe(0);
      expect(existsSync(mark)).toBe(false);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
