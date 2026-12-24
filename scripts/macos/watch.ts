// scripts/run-app.ts's side of watch-app.m: builds it, starts it before the app and reads what it says.
import { mkdtempSync, realpathSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export interface Watch {
  /** What was seen of the app, if anything: by then the watch has killed it. */
  seen(): string | null;
  /** To call once the app is gone: the watch says its last word. */
  end(): Promise<void>;
}

/** SIGKILL to every process running `app`, by its path (a test may have started a second one); how many. */
export function killAll(app: string): number {
  const listed = Bun.spawnSync(["ps", "-axwwo", "pid=,comm="], { stdout: "pipe" }).stdout.toString();
  const real = realpathSync(app);
  let found = 0;
  for (const line of listed.split("\n")) {
    const [, pid, path] = /^\s*(\d+)\s+(.*)$/.exec(line) ?? [];
    if (pid === undefined || (path !== app && path !== real)) continue;
    try {
      process.kill(Number(pid), "SIGKILL");
      found += 1;
    } catch {
      // Gone since it was listed.
    }
  }
  return found;
}

/** The watch over every process running `app`, already looking; `null` when it could not start. `onSeen` runs
 *  once, at the first thing seen, or if the watch dies: from there on nobody is looking, nor killing the app, so
 *  it must end every process of the run itself (`killAll`). */
export async function startWatch(app: string, onSeen: () => void): Promise<Watch | null> {
  const dir = mkdtempSync(join(tmpdir(), "linea-watch-"));
  const remove = () => rmSync(dir, { recursive: true, force: true });
  const bin = join(dir, "watch-app");
  const built = Bun.spawnSync(["xcrun", "clang", "-fobjc-arc", "-framework", "AppKit", join(import.meta.dir, "watch-app.m"), "-o", bin], { stdout: "inherit", stderr: "inherit" });
  if (built.exitCode !== 0) {
    remove();
    return null;
  }
  // LINEA_BACKGROUND_FORBID_ANY=1: the watch's own check, a run that must fail (a transparent window counts).
  const forbid = process.env.LINEA_BACKGROUND_FORBID_ANY === "1" ? ["--forbid-any"] : [];
  const child = Bun.spawn([bin, app, ...forbid], { stdin: "pipe", stdout: "pipe", stderr: "inherit" });
  let seen: string | null = null;
  let done = false;
  let looking = false;
  const ready = Promise.withResolvers<boolean>();
  const saw = (what: string) => {
    if (seen !== null) return;
    seen = what;
    // Before `ready` there is nothing of this run to end: a watch that refuses to start, because the app already
    // runs, must leave that one alone.
    if (looking) onSeen();
  };
  const reading = (async () => {
    let rest = "";
    const decoder = new TextDecoder();
    try {
      for await (const chunk of child.stdout) {
        const lines = (rest + decoder.decode(chunk, { stream: true })).split("\n");
        rest = lines.pop() ?? "";
        for (const line of lines) {
          console.error(`watch-app: ${line}`);
          const said = JSON.parse(line) as { ready?: number; violation?: string; done?: string };
          if (said.ready !== undefined) {
            looking = true;
            ready.resolve(true);
          }
          if (said.violation !== undefined) saw(said.violation);
          if (said.done !== undefined) done = true;
        }
      }
    } catch (error) {
      saw(`the watch said something unreadable: ${error}`);
    }
    if (!done) saw("the watch ended before the app did");
    ready.resolve(false);
  })();
  if (!(await ready.promise)) {
    remove();
    return null;
  }
  return {
    seen: () => seen,
    async end() {
      await child.stdin.end();
      await reading;
      await child.exited;
      remove();
    },
  };
}
