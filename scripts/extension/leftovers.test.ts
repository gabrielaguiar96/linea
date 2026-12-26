import { afterEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { kept, ofRun, processes, Run, type Process } from "./leftovers";

const place = mkdtempSync(join(tmpdir(), "leftovers-"));
const library = join(place, "Library");
mkdirSync(join(library, "Preferences"), { recursive: true });
mkdirSync(join(library, "WebKit"));
afterEach(() => {
  for (const left of Run.left(place)) rmSync(left, { recursive: true, force: true });
});
process.on("exit", () => rmSync(place, { recursive: true, force: true }));

/** It and its child write where they are, and end only by force. */
const STUBBORN = `trap '' TERM; (trap '' TERM; echo $$ > "$TMPDIR/child"; sleep 60; sleep 60) & echo here > "$TMPDIR/parent"; wait; wait`;
/** For what never comes, however busy the machine: each look is a `ps`, and a run is over only after a few. */
const SOON_MS = 30_000;
setDefaultTimeout(120_000);
const until = async (what: () => boolean) => {
  for (const from = Date.now(); !what(); await Bun.sleep(20)) if (Date.now() - from > SOON_MS) throw new Error("it never came");
};

describe.if(process.platform !== "win32")("what a run leaves on a person's Mac", () => {
  test("a run's processes are its commands', theirs, and any that names its folder, never this one", () => {
    const all: Process[] = [
      { pid: 1, parent: 0, command: "init" },
      { pid: 10, parent: 1, command: "bun owner-mac.ts --undo /tmp/linea-mac-a/" },
      { pid: 11, parent: 10, command: "ps" },
      { pid: 20, parent: 10, command: "bun test" },
      { pid: 21, parent: 20, command: "chrome" },
      { pid: 30, parent: 1, command: "Chrome --user-data-dir=/tmp/linea-mac-a/t/p" },
      { pid: 31, parent: 30, command: "renderer" },
      { pid: 40, parent: 1, command: "Chrome --user-data-dir=/tmp/linea-mac-ab/t/p" },
      { pid: 50, parent: 1, command: "/Applications/Google Chrome.app" },
    ];
    expect(ofRun(all, [20], "/tmp/linea-mac-a", 10).sort()).toEqual([20, 21, 30, 31]);
  });

  test("a command that lives by its stdin goes on for as long as it wants", async () => {
    const run = Run.start(library, place);
    expect((await run.run(["sh", "-c", 'cat; echo ended'], { cwd: place, quiet: true })).said).toBe("ended\n");
    const lives = run.run(["sh", "-c", 'echo up; cat; echo ended'], { cwd: place, quiet: true, open: true });
    expect(await Promise.race([lives, Bun.sleep(500).then(() => "still there")])).toBe("still there");
    expect(await run.end()).toEqual([]);
  });

  test("an interrupted run leaves no process, no folder and nothing in the Library but what was there", async () => {
    writeFileSync(join(library, "Preferences", "linea.plist"), "the person's, from before");
    const run = Run.start(library, place);
    const going = run.run(["sh", "-c", STUBBORN], { cwd: place });
    await until(() => existsSync(join(run.work, "t", "child")) && existsSync(join(run.work, "t", "parent")));
    writeFileSync(join(library, "Preferences", "com.google.chrome.for.testing.plist"), "");
    writeFileSync(join(library, "Preferences", "com.google.Chrome.plist"), "the person's");
    mkdirSync(join(library, "WebKit", "attach_gate"));
    const ours = ofRun(processes(), [], run.work);
    expect(await run.end(500, SOON_MS)).toEqual([]);
    await going;
    expect(existsSync(run.work)).toBe(false);
    expect(processes().filter(({ pid }) => ours.includes(pid))).toEqual([]);
    expect(processes().filter(({ command }) => command.includes(run.work))).toEqual([]);
    expect(kept(library)).toEqual([join("Preferences", "linea.plist")]);
    expect(existsSync(join(library, "Preferences", "com.google.Chrome.plist"))).toBe(true);
    // And nothing starts any more.
    expect((await run.run(["true"], { cwd: place })).code).toBe(1);
  });

  test("of a killed run nothing is left to start again, and whoever runs the same program elsewhere goes on", async () => {
    // As `bun test` with its browsers: its own command names no folder, and it opens another as one is closed.
    const again = join(place, "again.sh");
    writeFileSync(again, 'while :; do sh -c "echo here >> \\"$TMPDIR/opened\\"; sleep 60; : $TMPDIR/profile"; done\n');
    const others = [join(place, "elsewhere"), join(place, "linea-mac-another")].map((folder) => {
      mkdirSync(folder);
      return Bun.spawn(["sh", again], { env: { ...process.env, TMPDIR: folder }, detached: true });
    });
    const code = `import { Run } from ${JSON.stringify(join(import.meta.dir, "leftovers.ts"))};
      const run = Run.start(${JSON.stringify(library)}, ${JSON.stringify(place)});
      console.log(run.work);
      await run.run(["sh", ${JSON.stringify(again)}], { cwd: "." });`;
    const runner = Bun.spawn([process.execPath, "-e", code], { stdout: "pipe" });
    const work = new TextDecoder().decode((await runner.stdout.getReader().read()).value).trim();
    const opened = join(work, "t", "opened");
    let its: number[] = [];
    try {
      await until(() => existsSync(opened) && others.every((_, i) => existsSync(join(place, ["elsewhere", "linea-mac-another"][i], "opened"))));
      its = ofRun(processes(), [runner.pid], work).filter((pid) => pid !== runner.pid);
      expect(its.length).toBeGreaterThan(1);
      runner.kill("SIGKILL");
      await runner.exited;
      const beside = others.map((other) => ofRun(processes(), [other.pid], "/nowhere"));
      expect(await Run.again(work, library).end(2_000, SOON_MS)).toEqual([]);
      const gone = () => processes().filter(({ pid, command }) => its.includes(pid) || command.includes(`${work}/`));
      expect(gone()).toEqual([]);
      await Bun.sleep(500);
      expect([gone(), existsSync(work)]).toEqual([[], false]);
      // The very same processes: none was closed and opened again.
      expect(others.map((other) => ofRun(processes(), [other.pid], "/nowhere"))).toEqual(beside);
    } finally {
      for (const pid of ofRun(processes(), [...others.map((other) => other.pid), runner.pid, ...its], work)) process.kill(pid, "SIGKILL");
    }
  });

  test("while something of it still runs its folder stays, for the next time to find it by", async () => {
    const run = Run.start(library, place);
    const going = run.run(["sh", "-c", STUBBORN], { cwd: place });
    await until(() => existsSync(join(run.work, "t", "child")));
    // Nobody may signal it, as a process of the system's.
    const kill = process.kill;
    process.kill = (() => true) as typeof process.kill;
    const problems = await Run.again(run.work, library).end(200, 200);
    process.kill = kill;
    expect([problems.length > 0, problems.every((what) => /still runs/.test(what)), existsSync(run.work)]).toEqual([true, true, true]);
    expect(await run.end(200, SOON_MS)).toEqual([]);
    await going;
  });

  test("what a killed run left goes later", async () => {
    const run = Run.start(library, place);
    writeFileSync(join(library, "Preferences", "probe.plist"), "");
    // Nobody's child by now, and it names the folder.
    Bun.spawnSync(["sh", "-c", `(sh -c 'sleep 60; : ${run.work}/t' >/dev/null 2>&1 &)`]);
    expect(Run.left(place)).toEqual([run.work]);
    expect(await Run.again(run.work, library).end()).toEqual([]);
    expect(Run.left(place)).toEqual([]);
    expect(existsSync(join(library, "Preferences", "probe.plist"))).toBe(false);
    expect(processes().filter(({ command }) => command.includes(run.work))).toEqual([]);
    expect(() => Run.again(library, library)).toThrow("not a run");
  });
});
