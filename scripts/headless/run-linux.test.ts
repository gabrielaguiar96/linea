// run-linux.sh with LINEA_HEADLESS_ONLY=1 prepares the Xvfb, the D-Bus session and the environment and runs
// the command without starting the app (capture-modes.sh starts its own, after its fakes). Here every program
// it starts is a stand-in on the PATH, so no display and no app exist whatever the script does. Linux only:
// xvfb.sh reads /proc.
import { describe, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const SCRIPT = join(import.meta.dir, "run-linux.sh");

/** What the script does with `command`, and whether it started the app. */
function runs(command: string, more: Record<string, string> = {}, stubbed: Record<string, string> = {}) {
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
  for (const [name, body] of Object.entries(stubbed)) stub(name, body);
  try {
    const run = Bun.spawnSync(["sh", SCRIPT, command], {
      cwd: dir,
      env: { PATH: `${stubs}:/usr/bin:/bin`, HOME: dir, LINEA_HEADLESS_ONLY: "1", LINEA_APP_BIN: join(stubs, "app"), ...more },
      timeout: 20_000,
    });
    return { code: run.exitCode, out: run.stdout.toString().trim(), err: run.stderr.toString(), started: existsSync(mark) };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

describe.skipIf(process.platform !== "linux")("run-linux.sh", () => {
  test("headless_only_runs_the_command_without_the_app", () => {
    expect(runs('echo "ran:$LINEA_HEADLESS:$XVFB_DISPLAY:$DISPLAY"')).toEqual({ code: 0, out: "ran:1::97::97", err: "", started: false });
  });

  test("the_page_that_fills_the_home_is_never_the_real_one_in_a_test", () => {
    const page = (more: Record<string, string>) => runs('echo "$LINEA_YTMUSIC_URL"', more).out;
    expect(page({})).toBe("http://127.0.0.1:17999"); // nothing answers there
    expect(page({ LINEA_YTMUSIC_URL: "http://127.0.0.1:17915" })).toBe("http://127.0.0.1:17915");
    expect(page({ LINEA_SYNC_OFFLINE: "0" })).toBe("");
  });

  // The control port, answered by the app whose id is in the file `$1` of the run's folder.
  const answers = (pid: string) => `case "$*" in *window*) echo '{"visible":true}' ;; *) [ -s ${pid} ] && printf '{"control":{"pid":%s,"windows":1}}' "$(cat ${pid})" ;; esac`;
  const alive = (pid: number) => {
    try {
      // (One that ended and was not waited for still has its place.)
      return !/^State:\tZ/m.test(readFileSync(`/proc/${pid}/status`, "utf8"));
    } catch {
      return false;
    }
  };

  test("another_app_on_the_port_is_never_taken_for_this_runs_nor_ended", async () => {
    const other = Bun.spawn(["sleep", "60"]);
    const curl = `printf ${other.pid} > other\n${answers("other")}`;
    try {
      for (const app of ["exit 1", "exec sleep 30"]) {
        const { code, out, err } = runs("echo ran", { LINEA_HEADLESS_ONLY: "" }, { app, curl });
        expect([code, out]).toEqual([3, ""]);
        expect(err).toContain("another app answers");
        expect(alive(other.pid)).toBe(true);
      }
    } finally {
      other.kill();
    }
  });

  test("this_runs_own_app_is_ended_with_what_started_it", () => {
    const itself = "echo $$ > pid\nexec sleep 30";
    const launched = "sleep 30 &\necho $! > pid\nwait";
    for (const app of [itself, launched]) {
      const { code, out } = runs("cat pid", { LINEA_HEADLESS_ONLY: "" }, { app, curl: answers("pid") });
      expect([code, /^\d+$/.test(out)]).toEqual([0, true]);
      expect(alive(Number(out))).toBe(false);
    }
  });

  test("the_apps_whole_log_is_kept_when_the_run_fails_or_is_asked_to", () => {
    const says = (status: number) => `seq 100 > "$LINEA_CACHE_DIR/app.log"; exit ${status}`;
    expect(runs(says(0))).toMatchObject({ code: 0, err: "" });
    for (const [status, more] of [[3, {}], [0, { LINEA_KEEP_LOG: "1" }]] as const) {
      const { code, err } = runs(says(status), more);
      expect(code).toBe(status);
      const kept = /the app's log is kept in (.*)/.exec(err)![1];
      expect(readFileSync(kept, "utf8").split("\n")).toHaveLength(101);
      rmSync(kept);
    }
  });
});
