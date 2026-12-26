// A background run (run-app.ts, LINEA_BACKGROUND=1) never goes on without its watch: these kill the watch, or the
// run, and look for what is left. macOS only, with a fake app that opens no window (fake-app.c).
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative } from "node:path";
import { killAll } from "./watch";

/** The run must be over well before the app would have been waited for (60 s) or the command would end by itself. It says what
 *  hangs, never how quick the machine is: a run compiles its watch first, which on a busy Mac alone took over 10 s. */
const SOON_MS = 30_000;
const LIMIT = 120_000;

describe.if(process.platform === "darwin")("a background run and its watch", () => {
  let dir = "";
  let app = "";
  beforeAll(() => {
    dir = realpathSync(mkdtempSync(join(tmpdir(), "linea-watch-test-")));
    app = join(dir, "linea");
    const built = Bun.spawnSync(["xcrun", "clang", join(import.meta.dir, "fake-app.c"), "-o", app], { stderr: "inherit" });
    expect(built.exitCode).toBe(0);
  }, LIMIT);
  afterAll(() => {
    Bun.spawnSync(["pkill", "-9", "-f", dir]);
    rmSync(dir, { recursive: true, force: true });
  });

  /** What still runs of this test's folder: the app, a second one, the command. */
  const left = () => Bun.spawnSync(["pgrep", "-fl", dir], { stdout: "pipe" }).stdout.toString().trim();

  async function until(condition: () => boolean, withinMs = SOON_MS): Promise<boolean> {
    for (const end = Date.now() + withinMs; Date.now() < end; await Bun.sleep(20)) if (condition()) return true;
    return condition();
  }

  /** run-app.ts over the fake app, running `script` in a shell; what it says, as it says it. */
  function start(script: string, extra: Record<string, string> = {}) {
    const clean = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith("LINEA_")));
    const run = Bun.spawn(["bun", join(import.meta.dir, "../run-app.ts"), "sh", "-c", script, dir], {
      env: { ...clean, LINEA_BACKGROUND: "1", LINEA_APP_BIN: app, LINEA_CONTROL_PORT: "17990", ...extra },
      stdin: "ignore",
      stdout: "ignore",
      stderr: "pipe",
    });
    const said = { text: "" };
    void (async () => {
      const decoder = new TextDecoder();
      for await (const chunk of run.stderr) said.text += decoder.decode(chunk, { stream: true });
    })();
    const watchPid = async () => {
      expect(await until(() => /"ready":\d+/.test(said.text))).toBe(true);
      return Number(/"ready":(\d+)/.exec(said.text)?.[1]);
    };
    /** The exit code, or `null` when the run is still there after `SOON_MS`. */
    const ends = async () => {
      const code = await Promise.race([run.exited, Bun.sleep(SOON_MS).then(() => null)]);
      if (code === null) run.kill(9);
      return code;
    };
    return { run, said, watchPid, ends };
  }

  test("a_watch_that_dies_while_the_app_starts_ends_the_app_and_no_command_runs", async () => {
    const ran = join(dir, "ran-1");
    const { said, watchPid, ends } = start(`touch '${ran}'`, { FAKE_SILENT: "1" });
    const watch = await watchPid();
    expect(await until(() => left().includes(app))).toBe(true);
    process.kill(watch, "SIGKILL");
    expect(await ends()).toBe(4);
    expect(left()).toBe("");
    expect(existsSync(ran)).toBe(false);
    expect(said.text).toContain("the watch ended before the app did");
  }, LIMIT);

  test("a_watch_that_dies_during_the_command_ends_the_app_the_command_and_an_app_of_its_own", async () => {
    const ran = join(dir, "ran-2");
    const { watchPid, ends } = start(`'${app}' & touch '${ran}'; sleep 60; touch '${ran}-end'`);
    const watch = await watchPid();
    expect(await until(() => existsSync(ran))).toBe(true);
    process.kill(watch, "SIGKILL");
    expect(await ends()).toBe(4);
    expect(left()).toBe("");
    expect(existsSync(`${ran}-end`)).toBe(false);
  }, LIMIT);

  test("an_app_given_by_a_relative_path_and_everything_the_command_started_end_with_the_watch", async () => {
    const ran = join(dir, "ran-5");
    // The command's own app, by the variable from another folder, and by a name of its own; and a child that is no app.
    const { watchPid, ends } = start(`cd '${dir}'; "$LINEA_APP_BIN" & ./linea & sh -c 'sleep 60; touch "${ran}-late"' & touch '${ran}'; wait`, { LINEA_APP_BIN: relative(process.cwd(), app) });
    const watch = await watchPid();
    expect(await until(() => existsSync(ran))).toBe(true);
    process.kill(watch, "SIGKILL");
    expect(await ends()).toBe(4);
    expect(left()).toBe("");
  }, LIMIT);

  test("what_a_command_left_running_ends_with_the_run", async () => {
    // The command is over once both of its own run: an app beside the run's, and a child that is no app.
    const go = join(dir, "go");
    const { ends } = start(`"$LINEA_APP_BIN" & sh -c 'sleep 60; touch "${dir}/late"' & until [ -e '${go}' ]; do sleep 0.05; done; exit 0`);
    const running = (what: string) => left().split("\n").filter((line) => line.replace(/^\d+ /, "").startsWith(what)).length;
    expect(await until(() => running(app) === 2 && running("sh -c sleep 60") === 1)).toBe(true);
    writeFileSync(go, "");
    expect(await ends()).toBe(0);
    expect(left()).toBe("");
  }, LIMIT);

  test("an_app_is_known_by_the_file_it_runs_however_it_was_started", async () => {
    const env = { ...process.env, LINEA_BACKGROUND: "1", LINEA_CONTROL_PORT: "17992", FAKE_SILENT: "1" };
    const other = Bun.spawn(["./linea"], { cwd: dir, env });
    try {
      expect(await until(() => killAll(app) === 1)).toBe(true);
      expect(await Promise.race([other.exited.then(() => other.signalCode), Bun.sleep(SOON_MS)])).toBe("SIGKILL");
      // A binary that is gone (built again meanwhile) is no error.
      expect(killAll(join(dir, "gone"))).toBe(0);
      expect(killAll(relative(process.cwd(), join(dir, "gone")))).toBe(0);
    } finally {
      other.kill(9);
    }
  }, LIMIT);

  test("a_run_told_to_stop_ends_the_command_before_the_app_and_its_watch", async () => {
    const ran = join(dir, "ran-3");
    // Told to end, the command says whether the app was still there.
    const { run, watchPid, ends } = start(`trap 'kill -0 $LINEA_APP_PID && touch "${ran}-first"; exit' TERM; touch '${ran}'; while :; do sleep 0.05; done`);
    await watchPid();
    expect(await until(() => existsSync(ran))).toBe(true);
    run.kill("SIGTERM");
    expect(await ends()).toBe(143);
    expect(existsSync(`${ran}-first`)).toBe(true);
    expect(left()).toBe("");
  }, LIMIT);

  test("a_run_told_to_stop_while_the_app_starts_runs_no_command", async () => {
    const ran = join(dir, "ran-4");
    const { run, watchPid, ends } = start(`touch '${ran}'`, { FAKE_SILENT: "1" });
    await watchPid();
    expect(await until(() => left().includes(app))).toBe(true);
    run.kill("SIGTERM");
    expect(await ends()).toBe(143);
    expect(left()).toBe("");
    expect(existsSync(ran)).toBe(false);
  }, LIMIT);

  test("an_app_already_running_is_left_alone", async () => {
    const other = Bun.spawn([app], { env: { ...process.env, LINEA_BACKGROUND: "1", LINEA_CONTROL_PORT: "17991", FAKE_SILENT: "1" } });
    try {
      const { ends } = start("true");
      expect(await ends()).toBe(2);
      expect(other.exitCode).toBeNull();
      expect(other.signalCode).toBeNull();
    } finally {
      other.kill(9);
      await other.exited;
    }
  }, LIMIT);
});
