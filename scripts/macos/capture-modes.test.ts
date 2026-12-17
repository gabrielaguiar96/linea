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
});
