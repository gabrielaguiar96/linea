// run-linux.sh with LINEA_HEADLESS_ONLY=1 prepares the Xvfb, the D-Bus session and the environment and runs
// the command without starting the app (capture-modes.sh starts its own, after its fakes). Here every program
// it starts is a stand-in on the PATH, so no display and no app exist whatever the script does. Linux only:
// xvfb.sh reads /proc.
import { describe, expect, setDefaultTimeout, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

const SCRIPT = join(import.meta.dir, "run-linux.sh");

/** The control port, answered by the app whose id is the first in the file `pid`. */
const answers = (pid: string) => `case "$*" in *window*) echo '{"visible":true}' ;; *) [ -s ${pid} ] && printf '{"control":{"pid":%s,"windows":1}}' "$(head -n 1 ${pid})" ;; esac`;

/** The stand-ins, in `dir`, with the environment that has them; and the file each start of the app adds its pid to. */
function standIns(dir: string, stubbed: Record<string, string> = {}) {
  const stubs = join(dir, "stubs");
  const pids = join(dir, "pids");
  mkdirSync(stubs);
  const stub = (name: string, body: string) => {
    writeFileSync(join(stubs, name), `#!/bin/sh\n${body}\n`);
    chmodSync(join(stubs, name), 0o755);
  };
  // The Xvfb writes a display number to the -displayfd descriptor (fd 3) and waits.
  stub("Xvfb", "echo 97 >&3\nexec sleep 30");
  // dbus-run-session: drop the arguments up to `--`, then run what follows.
  stub("dbus-run-session", 'while [ "$1" != "--" ]; do shift; done\nshift\nexec "$@"');
  stub("app", `echo $$ >> "${pids}"\nexec sleep 300`);
  // The control server of the app that was started, always there with a window on screen.
  stub("curl", answers(pids));
  for (const [name, body] of Object.entries(stubbed)) stub(name, body);
  return { pids, env: { PATH: `${stubs}:/usr/bin:/bin`, HOME: dir, LINEA_HEADLESS_ONLY: "1", LINEA_APP_BIN: join(stubs, "app") } };
}

/** What the script does with `command`, and whether it started the app. */
function runs(command: string, more: Record<string, string> = {}, stubbed: Record<string, string> = {}) {
  const dir = mkdtempSync(join(tmpdir(), "run-linux-"));
  const { env, pids } = standIns(dir, stubbed);
  try {
    const run = Bun.spawnSync(["sh", SCRIPT, command], {
      cwd: dir,
      env: { ...env, ...more },
      timeout: 20_000,
    });
    return { code: run.exitCode, out: run.stdout.toString().trim(), err: run.stderr.toString(), started: existsSync(pids) };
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

  test("a_run_that_is_stopped_leaves_no_process_behind", async () => {
    const dir = mkdtempSync(join(tmpdir(), "run-linux-"));
    const { env, pids } = standIns(dir);
    const eventually = async (done: () => boolean) => {
      for (let i = 0; i < 100 && !done(); i++) await Bun.sleep(100);
      return done();
    };
    try {
      const command = `echo $$ >> ${pids}; exec sleep 300`;
      const run = Bun.spawn(["sh", SCRIPT, command], { cwd: dir, env: { ...env, LINEA_HEADLESS_ONLY: "" }, stdout: "ignore", stderr: "ignore" });
      const started = () => (existsSync(pids) ? readFileSync(pids, "utf8").trim().split("\n").map(Number) : []);
      expect(await eventually(() => started().length === 2)).toBe(true); // the app, then the command
      const [app, cmd] = started();
      run.kill("SIGTERM");
      expect(await run.exited).toBe(143);
      expect([alive(app), alive(cmd)]).toEqual([false, false]);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  }, 30_000);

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
