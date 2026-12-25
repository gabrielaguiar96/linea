// What a run of owner-mac.ts starts and writes on a person's Mac, all under one folder, and how all of it goes: at the end, at
// a Ctrl-C, or later (`--undo`) when the run itself was killed.
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { basename, join, resolve } from "node:path";

/** Short, and not the system's own temporary folder: Chrome puts a socket under it, and a socket's path has 104 bytes at most. */
export const PLACE = "/tmp";
const PREFIX = "linea-mac-";
/** The app's own runner stops its app and deletes its cache in this time. */
const ENDS_MS = 20_000;
/** Where macOS keeps, by a program's name, what it wrote by itself. */
const KEPT = ["Caches", "HTTPStorages", "Preferences", "Saved Application State", "WebKit"];
/** The names of this run's programs there: the app the person has goes by another (its bundle's). */
const OURS = /^(com\.google\.chrome\.for\.testing.*|(attach_gate|linea|probe)(\.plist|\.binarycookies)?)$/i;

export interface Process {
  pid: number;
  parent: number;
  command: string;
}

export function processes(): Process[] {
  const rows = Bun.spawnSync(["ps", "-axo", "pid=,ppid=,command="]).stdout.toString().split("\n");
  return rows.flatMap((row) => {
    const [, pid, parent, command] = row.match(/^\s*(\d+)\s+(\d+)\s+(.*)$/) ?? [];
    return pid ? [{ pid: Number(pid), parent: Number(parent), command }] : [];
  });
}

/** Of `all`: `roots`, any that names `work`, and what these started; never this one, nor who started it. By the folder alone, and
 *  not by a program's name: the person may have the same one open. */
export function ofRun(all: Process[], roots: readonly number[], work: string, self = process.pid): number[] {
  const kept = new Set<number>();
  for (let pid: number | undefined = self; pid && !kept.has(pid); pid = all.find((one) => one.pid === pid)?.parent) kept.add(pid);
  const found = new Set(all.filter(({ pid, command }) => roots.includes(pid) || command.includes(`${work}/`)).map(({ pid }) => pid));
  for (let before = -1; before !== found.size; ) {
    before = found.size;
    for (const { pid, parent } of all) if (found.has(parent) && !kept.has(parent)) found.add(pid);
  }
  return [...found].filter((pid) => !kept.has(pid));
}

const signal = (pids: readonly number[], name: "SIGTERM" | "SIGKILL") => {
  for (const pid of pids) {
    try {
      process.kill(pid, name);
    } catch {
      // Gone since it was listed.
    }
  }
};

/** What the system wrote under this run's names, as `Preferences/linea.plist`. */
export function kept(library: string): string[] {
  return KEPT.flatMap((folder) => (existsSync(join(library, folder)) ? readdirSync(join(library, folder)) : []).filter((name) => OURS.test(name)).map((name) => join(folder, name)));
}

const LIST = "library.json";

export class Run {
  private readonly children = new Set<ReturnType<typeof Bun.spawn>>();
  private ending: Promise<string[]> | null = null;

  private constructor(readonly work: string, private readonly library: string) {}

  static start(library = join(homedir(), "Library"), place = PLACE): Run {
    const work = mkdtempSync(join(place, PREFIX));
    mkdirSync(join(work, "t"));
    writeFileSync(join(work, LIST), JSON.stringify(kept(library)));
    return new Run(work, library);
  }

  /** The runs a kill left behind. */
  static left(place = PLACE): string[] {
    return readdirSync(place).filter((name) => name.startsWith(PREFIX)).map((name) => join(place, name));
  }

  /** One of `left`'s. */
  static again(work: string, library = join(homedir(), "Library")): Run {
    if (!basename(work).startsWith(PREFIX) || !existsSync(join(work, LIST))) throw new Error(`${work} is not a run of this script`);
    return new Run(resolve(work), library);
  }

  /** The command's exit code. In a group of its own, so that a Ctrl-C reaches it through `end` alone; whatever it writes to the
   *  temporary folder, or downloads with `bun x`, goes with the run. Its stdin is at its end from the start, unless `open`: then it
   *  ends with this process. */
  async run(argv: string[], { cwd, env = {}, quiet = false, open = false }: { cwd: string; env?: Record<string, string>; quiet?: boolean; open?: boolean }): Promise<{ code: number; said: string }> {
    if (this.ending) return { code: 1, said: "" };
    // Under a shell that has the run's folder in its name for as long as the command goes: most commands do not (`bun test`), and
    // once this one is killed nothing else would say whose they are.
    const child = Bun.spawn(["/bin/sh", "-c", '"$@"; exit $?', `${this.work}/run`, ...argv], { cwd, detached: true, env: { ...process.env, TMPDIR: `${join(this.work, "t")}/`, BUN_INSTALL_CACHE_DIR: join(this.work, "bun"), ...env }, stdin: open ? "pipe" : "ignore", stdout: quiet ? "pipe" : "inherit", stderr: "inherit" });
    this.children.add(child);
    const said = quiet ? await new Response(child.stdout as ReadableStream).text() : "";
    const code = await child.exited;
    // Kept until the end: what it started may outlive it.
    return { code, said };
  }

  /** Everything of the run ends and goes. What could not be deleted, or still runs. */
  end(endsMs = ENDS_MS, killsMs = 5_000): Promise<string[]> {
    return (this.ending ??= this.sweep(endsMs, killsMs));
  }

  /** The commands under way. */
  private get going(): number[] {
    return [...this.children].filter((child) => child.exitCode === null && child.signalCode === null).map((child) => child.pid);
  }

  private async sweep(endsMs: number, killsMs: number): Promise<string[]> {
    // By number and command: a number that is somebody else's by now is not the run's.
    const known = new Map<number, string>();
    const still = () => {
      const all = processes();
      const roots = all.filter(({ pid, command }) => known.get(pid) === command).map(({ pid }) => pid);
      const pids = new Set(ofRun(all, [...roots, ...this.going], this.work));
      const now = all.filter(({ pid }) => pids.has(pid));
      for (const { pid, command } of now) known.set(pid, command);
      return now.map(({ pid }) => pid);
    };
    // Looked for again each time: one that is ending may still start another.
    const until = async (name: "SIGTERM" | "SIGKILL", withinMs: number) => {
      const told = new Set<number>();
      for (const from = Date.now(); ; await Bun.sleep(50)) {
        const pids = still();
        if (pids.length === 0 || Date.now() - from > withinMs) return pids;
        signal(pids.filter((pid) => !told.has(pid)), name);
        for (const pid of pids) told.add(pid);
      }
    };
    await until("SIGTERM", endsMs);
    const left = await until("SIGKILL", killsMs);
    // Its folder is what it is known by the next time.
    if (left.length > 0) return left.map((pid) => `process ${pid} still runs (${known.get(pid)!.slice(0, 120)}); its folder, ${this.work}, was kept for \`--undo\``);
    const problems: string[] = [];
    const before = new Set(JSON.parse(readFileSync(join(this.work, LIST), "utf8")) as string[]);
    for (const path of [...kept(this.library).filter((name) => !before.has(name)).map((name) => join(this.library, name)), this.work]) {
      try {
        rmSync(path, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
      } catch (error) {
        problems.push(`${path} was not deleted: ${error instanceof Error ? error.message : error}`);
      }
    }
    return problems;
  }
}
