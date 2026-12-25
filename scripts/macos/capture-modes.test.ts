// scripts/macos/capture-modes.sh opens the app's window and captures the screen, so it refuses to start
// outside CI unless a person sets LINEA_ALLOW_WINDOWS=1 (AGENTS.md, rule 4). Here it runs from an empty
// directory with every program it starts (bun, curl, screencapture, ffmpeg) replaced by a stand-in that only
// leaves a mark, so nothing opens whatever the script does.
import { afterAll, describe, expect, setDefaultTimeout, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// For a script that hangs, not for a slow machine.
setDefaultTimeout(60_000);

const SCRIPT = join(import.meta.dir, "capture-modes.sh");
// A POSIX shell script with POSIX stand-ins: Windows has neither.
const posix = process.platform !== "win32";
if (!posix) console.log("SKIP capture-modes.sh tests: not on Windows");

const dirs: string[] = [];
afterAll(() => {
  for (const dir of dirs) rmSync(dir, { recursive: true, force: true });
});

/** The script in an empty directory with stand-ins for its programs, and the file they leave their marks in. */
function run(env: Record<string, string>, extraStubs: Record<string, string> = {}) {
  const dir = mkdtempSync(join(tmpdir(), "capture-modes-"));
  dirs.push(dir);
  const stubs = join(dir, "stubs");
  const mark = join(dir, "started");
  mkdirSync(stubs);
  const stub = (name: string, body: string) => {
    writeFileSync(join(stubs, name), `#!/bin/sh\n${body}\n`);
    chmodSync(join(stubs, name), 0o755);
  };
  for (const tool of ["bun", "curl", "screencapture", "ffmpeg"]) stub(tool, `echo ${tool} >> "${mark}"\nexit 1`);
  for (const [name, body] of Object.entries(extraStubs)) stub(name, body);
  const result = Bun.spawnSync(["sh", SCRIPT, join(dir, "shots")], { cwd: dir, env: { PATH: `${stubs}:/usr/bin:/bin`, HOME: dir, ...env }, timeout: 30_000 });
  return { run: result, mark, shots: join(dir, "shots") };
}

const REFUSAL = "runs in CI (CI=true) or with LINEA_ALLOW_WINDOWS=1";
// `uname` and an instant `sleep`: the loop that waits for the lyrics fake (61 turns of 0.5 s) must not outlast the test.
const on = (os: string) => ({ uname: `echo ${os}`, sleep: "exit 0", locale: "echo pt_BR.utf8" });

describe("capture-modes.sh", () => {
  test.skipIf(!posix)("without CI=true or LINEA_ALLOW_WINDOWS=1 it refuses before starting anything", () => {
    const { run: result, mark, shots } = run({});
    expect(result.exitCode).toBe(2);
    expect(result.stderr.toString()).toContain(REFUSAL);
    expect(existsSync(mark)).toBe(false);
    expect(existsSync(shots)).toBe(false);
  });

  test.skipIf(!posix)("headless_on_a_mac_refuses", () => {
    const { run: result, mark } = run({ LINEA_HEADLESS: "1", DISPLAY: ":9", XVFB_DISPLAY: ":9" }, on("Darwin"));
    expect(result.exitCode).toBe(2);
    expect(result.stderr.toString()).toContain(REFUSAL);
    expect(existsSync(mark)).toBe(false);
  });

  test.skipIf(!posix)("headless_without_a_display_refuses", () => {
    const { run: result, mark } = run({ LINEA_HEADLESS: "1" }, on("Linux"));
    expect(result.exitCode).toBe(2);
    expect(result.stderr.toString()).toContain(REFUSAL);
    expect(existsSync(mark)).toBe(false);
  });

  test.skipIf(!posix)("headless_on_a_real_display_refuses", () => {
    const extras: Record<string, string>[] = [{}, { XVFB_DISPLAY: ":9" }];
    for (const extra of extras) {
      const { run: result, mark } = run({ LINEA_HEADLESS: "1", DISPLAY: ":0", ...extra }, on("Linux"));
      expect(result.exitCode).toBe(2);
      expect(result.stderr.toString()).toContain(REFUSAL);
      expect(existsSync(mark)).toBe(false);
    }
  });

  test.skipIf(!posix)("headless_without_the_ptbr_locale_makes_it_or_fails", () => {
    // No pt_BR in `locale -a` and a `localedef` that makes nothing: the run stops (5) before starting a fake.
    const { run: result, mark } = run({ LINEA_HEADLESS: "1", DISPLAY: ":9", XVFB_DISPLAY: ":9" }, { ...on("Linux"), locale: "echo C", localedef: "exit 1" });
    expect(result.exitCode).toBe(5);
    expect(result.stderr.toString()).toContain("pt_BR.UTF-8");
    expect(existsSync(mark)).toBe(false);
  });

  test.skipIf(!posix)("headless_on_linux_with_a_display_starts", () => {
    // Past the lock the script starts its fakes (the `bun` stand-in leaves its mark); what follows is not this test's.
    const { mark } = run({ LINEA_HEADLESS: "1", DISPLAY: ":9", XVFB_DISPLAY: ":9" }, on("Linux"));
    expect(existsSync(mark)).toBe(true);
  });
});

describe("window-geometry.sh", () => {
  const GEOMETRY = join(import.meta.dir, "../headless/window-geometry.sh");
  /** An X server that shows the windows 11 (10 x 10) and 12 (380 x 600, at 30,40) of pid 7. */
  function geometry(width: string, height: string) {
    const dir = mkdtempSync(join(tmpdir(), "window-geometry-"));
    dirs.push(dir);
    const stub = (name: string, body: string) => {
      writeFileSync(join(dir, name), `#!/bin/sh\n${body}\n`);
      chmodSync(join(dir, name), 0o755);
    };
    stub("xdotool", 'echo 11\necho 12');
    stub(
      "xwininfo",
      `case "$2" in
  11) printf '  Absolute upper-left X:  0\\n  Absolute upper-left Y:  0\\n  Width: 10\\n  Height: 10\\n' ;;
  12) printf '  Absolute upper-left X:  30\\n  Absolute upper-left Y:  40\\n  Width: 380\\n  Height: 600\\n' ;;
  *) exit 1 ;;
esac`,
    );
    return Bun.spawnSync(["sh", GEOMETRY, "7", width, height], { env: { PATH: `${dir}:/usr/bin:/bin` } });
  }

  test.skipIf(!posix)("it_gives_the_place_of_the_window_of_that_size", () => {
    const result = geometry("380", "600");
    expect(result.exitCode).toBe(0);
    expect(result.stdout.toString().trim()).toBe("30 40");
  });

  test.skipIf(!posix)("it_fails_when_no_window_has_that_size", () => {
    const result = geometry("800", "600");
    expect(result.exitCode).toBe(1);
    expect(result.stdout.toString()).toBe("");
    expect(result.stderr.toString()).toContain("800x600");
  });
});
