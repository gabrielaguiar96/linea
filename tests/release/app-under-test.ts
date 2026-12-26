// One installed Linea, 0.0.1, for one test of the update e2e (tests/e2e/update.e2e.test.ts): it is written over, ended and
// opened again, so each test has its own, in a folder of its own, with its own config and cache.
//
// Who opens the app again after "Restart now" is the system on macOS (`open`) and the installer on Windows: neither gives
// it this process's environment. There the test's variables are put in the session of the machine, a CI one that is thrown
// away, and the app is always on the default port.
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { chmodSync, closeSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, readlinkSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { okWith } from "../e2e/ctl-ok";

const PORT = 17900;
/** Where nothing answers: Linea opens on its Home, which would fill itself from the real YouTube Music. */
const NOWHERE = "http://127.0.0.1:17999";
const { platform } = process;

export const ctl = okWith((...argv: string[]) => run(argv, { port: PORT }));

/** The package of a folder that build-update-fixture.sh wrote. */
export function packageOf(folder: string): string {
  const name = readdirSync(folder).find((file) => /(\.AppImage|\.app\.tar\.gz|-setup\.exe)$/.test(file));
  if (!name) throw new Error(`no package in ${folder}`);
  return join(folder, name);
}

export class AppUnderTest {
  private constructor(
    readonly folder: string,
    /** What an update replaces: its bytes say whether it did. */
    readonly binary: string,
    private readonly program: string,
  ) {}

  private env: Record<string, string> = {};
  private started: ChildProcess | null = null;
  exitCode: number | null = null;

  static install(old: string): AppUnderTest {
    if (platform === "linux" ? process.env.LINEA_HEADLESS !== "1" : process.env.LINEA_ALLOW_WINDOWS !== "1") {
      throw new Error("this opens the app's window: under run-linux.sh, or on a CI machine with LINEA_ALLOW_WINDOWS=1");
    }
    const folder = realpathSync.native(mkdtempSync(join(tmpdir(), "linea-update-")));
    for (const name of ["app", "tmp", "config", "cache"]) mkdirSync(join(folder, name));
    // Its first opening was seen (`src/onboarding/`): it opens on its Home.
    writeFileSync(join(folder, "config/settings.json"), JSON.stringify({ onboarded: true }));
    const into = join(folder, "app");
    const from = packageOf(old);
    if (platform === "linux") {
      const file = join(into, "Linea.AppImage");
      copyFileSync(from, file);
      chmodSync(file, 0o755);
      return new AppUnderTest(folder, file, file);
    }
    if (platform === "darwin") {
      execFileSync("tar", ["-xzf", from, "-C", into]);
      const program = join(into, "Linea.app/Contents/MacOS/linea");
      // As a browser leaves what it downloads, once the person let it open ("Open Anyway", the 0x40) and moved it in the
      // Finder (0x100): without that move the system runs a copy of its own, read-only, from another place.
      execFileSync("xattr", ["-w", "com.apple.quarantine", `01c1;${Math.floor(Date.now() / 1000).toString(16)};Safari;`, join(into, "Linea.app")]);
      return new AppUnderTest(folder, program, program);
    }
    // (NSIS takes no quotes there: a CI machine's folder has no space to ask for any.)
    execFileSync(from, ["/S", `/D=${into}`]);
    const program = join(into, "linea.exe");
    return new AppUnderTest(folder, program, program);
  }

  get packages(): string[] {
    try {
      return readdirSync(join(this.folder, "cache/updates"));
    } catch {
      return [];
    }
  }

  sha256(): string {
    return new Bun.CryptoHasher("sha256").update(readFileSync(this.binary)).digest("hex");
  }

  async launch(given: Record<string, string>): Promise<void> {
    this.env = {
      LINEA_CONFIG_DIR: join(this.folder, "config"),
      LINEA_CACHE_DIR: join(this.folder, "cache"),
      LINEA_CONTROL_PORT: String(PORT),
      // As the release: whoever takes the app's place finds it free.
      LINEA_ONE_INSTANCE: "1",
      LINEA_SYNC_OFFLINE: "1",
      LINEA_YTMUSIC_URL: NOWHERE,
      LINEA_INNERTUBE_URL: NOWHERE,
      LINEA_LRCLIB_URL: NOWHERE,
      LINEA_NETEASE_URL: NOWHERE,
      LINEA_ITUNES_URL: NOWHERE,
      ...given,
    };
    session(this.env, true);
    if (platform === "darwin") {
      // By the system, as from the Finder: what the system lets an app do to its own `.app` depends on who started it.
      const log = join(this.folder, "app.log");
      execFileSync("open", ["-n", "-g", "--stdout", log, "--stderr", log, join(this.folder, "app/Linea.app")]);
      await this.answers();
      return;
    }
    // An AppImage unpacks itself there (a machine with no FUSE), so that all it runs is of this folder.
    const own = platform === "linux" ? { TMPDIR: join(this.folder, "tmp"), APPIMAGE_EXTRACT_AND_RUN: "1" } : {};
    const log = openSync(join(this.folder, "app.log"), "a");
    this.exitCode = null;
    const started = spawn(this.program, [], { env: { ...process.env, ...this.env, ...own }, stdio: ["ignore", log, log] });
    closeSync(log);
    started.on("exit", (code) => {
      this.exitCode = code;
    });
    this.started = started;
    await this.answers();
  }

  /** The control CLI answers, by an app of this folder. */
  async answers(otherThan = 0): Promise<number> {
    return until("the app answers", async () => {
      const { pid } = ((await ctl("state")) as { control: { pid: number } }).control;
      if (!this.running().includes(pid)) throw new Error(`the port is of another app (${pid})`);
      return pid !== otherThan && pid;
    }, 90_000);
  }

  /** A second start of the same program, with a port of its own to be told apart: the code it ends with. */
  async startedAgain(): Promise<number> {
    const own = platform === "linux" ? { TMPDIR: join(this.folder, "tmp"), APPIMAGE_EXTRACT_AND_RUN: "1" } : {};
    const second = Bun.spawn([this.program], { env: { ...process.env, ...this.env, ...own, LINEA_CONTROL_PORT: String(PORT + 1) }, stdio: ["ignore", "ignore", "ignore"] });
    const late = setTimeout(() => second.kill("SIGKILL"), 60_000);
    try {
      return await second.exited;
    } finally {
      clearTimeout(late);
    }
  }

  /** Every process whose program is in this folder. */
  running(): number[] {
    const inside = (path: string) => path.startsWith(this.folder);
    if (platform === "linux") {
      return readdirSync("/proc").filter((pid) => /^\d+$/.test(pid)).map(Number).filter((pid) => {
        try {
          return inside(readlinkSync(`/proc/${pid}/exe`));
        } catch {
          return false; // gone, or another's
        }
      });
    }
    const [command, args] =
      platform === "darwin"
        ? ["ps", ["-axo", "pid=,comm="]]
        : ["powershell", ["-NoProfile", "-Command", "Get-Process | Where-Object Path | ForEach-Object { \"$($_.Id) $($_.Path)\" }"]];
    const lines = execFileSync(command as string, args as string[], { encoding: "utf8" }).split(/\r?\n/);
    return lines.map((line) => /^\s*(\d+)\s+(.*)$/.exec(line)).filter((match) => match && inside(match[2])).map((match) => Number(match![1]));
  }

  async gone(limitMs = 90_000): Promise<void> {
    // (A child not waited for yet still has its place in the list.)
    await until("the app is gone", async () => this.running().length === 0 && (this.started === null || this.exitCode !== null || this.started.signalCode !== null), limitMs);
  }

  log(): string {
    const file = join(this.folder, "app.log");
    return existsSync(file) ? readFileSync(file, "utf8") : "";
  }

  /** Ended, never asked to quit: with a new version ready, that would install it as all this goes away. */
  async teardown(): Promise<void> {
    await until("the app is ended", async () => {
      const left = this.running();
      for (const pid of left) {
        try {
          // (On Windows the web view's processes outlive the app for a while, with its folders open.)
          if (platform === "win32") execFileSync("taskkill", ["/T", "/F", "/PID", String(pid)], { stdio: "ignore" });
          else process.kill(pid, "SIGKILL");
        } catch {
          // gone meanwhile
        }
      }
      return left.length === 0;
    }, 10_000);
    session(this.env, false);
    if (platform === "win32") {
      // `_?=`: it uninstalls from where it is, and is waited for.
      const into = join(this.folder, "app");
      execFileSync(join(into, "uninstall.exe"), ["/S", `_?=${into}`]);
    }
    rmSync(this.folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  }
}

/** The machine's session has these variables, for an app that something else opens; or no longer has them. */
function session(vars: Record<string, string>, has: boolean): void {
  if (platform === "darwin") for (const [name, value] of Object.entries(vars)) execFileSync("launchctl", has ? ["setenv", name, value] : ["unsetenv", name]);
  if (platform === "win32") {
    // At once: each one alone is a PowerShell more, and a word to every window of the machine.
    const set = Object.entries(vars).map(([name, value]) => `[Environment]::SetEnvironmentVariable('${name}', ${has ? `'${value}'` : "$null"}, 'User')`);
    execFileSync("powershell", ["-NoProfile", "-Command", set.join("; ")]);
  }
}

export async function until<T>(what: string, read: () => Promise<T | false | undefined | null>, limitMs: number): Promise<T> {
  const from = Date.now();
  let last: unknown;
  for (;;) {
    try {
      const now = await read();
      if (now) return now;
      last = now;
    } catch (error) {
      last = error;
    }
    if (Date.now() - from > limitMs) throw new Error(`${what}: not in ${limitMs} ms (${last})`);
    await Bun.sleep(200);
  }
}
