// scripts/embed-gate/run.sh on Linux: its own place (Xvfb, D-Bus session, no sound) is checked, never
// trusted from LINEA_GATE_PLACE=own, and its own Xvfb goes by pid however the run ends. The gate app and
// the probe are stand-ins here (LINEA_GATE_EXAMPLES), so nothing reaches YouTube.
// Needs Xvfb, dbus-run-session and jq; without them (or off Linux) the tests say so and pass.
import { describe, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const RUN = join(import.meta.dir, "run.sh");
const missing = ["Xvfb", "dbus-run-session", "jq"].filter((tool) => Bun.spawnSync(["sh", "-c", `command -v ${tool}`]).exitCode !== 0);
const usable = process.platform === "linux" && missing.length === 0;
if (!usable) console.log(`SKIP run.sh tests: ${process.platform === "linux" ? `missing ${missing.join(", ")}` : "Linux only"}`);

/** A process that is alive (signal 0 reaches it). */
const alive = (pid: number) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

async function until(condition: () => boolean, timeoutMs: number): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (condition()) return true;
    await Bun.sleep(50);
  }
  return condition();
}

/** Stand-ins for the gate app and the probe. The app writes its env to `env.txt`, then sleeps
 *  `sleepS` seconds and records `done`; the probe reads its stdin to the end. */
function examples(sleepS: number): string {
  const dir = mkdtempSync(join(tmpdir(), "gate-examples-"));
  const gate = join(dir, "embed_gate");
  writeFileSync(
    gate,
    `#!/bin/sh
env > "${dir}/env.txt"
sleep ${sleepS}
echo '{"kind":"done","videos":0}' >> "$LINEA_GATE_OUT"
`,
  );
  const probe = join(dir, "probe");
  writeFileSync(probe, "#!/bin/sh\ncat > /dev/null\n");
  chmodSync(gate, 0o755);
  chmodSync(probe, 0o755);
  return dir;
}

/** The Xvfb serving `:display`, found by its command line (the run's own, whatever it says of itself). */
const xvfbOn = (display: number) => {
  const found = Bun.spawnSync(["pgrep", "-f", `^Xvfb :${display} `]).stdout.toString().trim().split("\n").filter(Boolean).map(Number);
  return found.length === 1 ? found[0] : null;
};

/** Ends `run`, whatever the test found: by SIGTERM, whose trap takes its Xvfb and its inner run along. A SIGKILL
 *  runs no trap: a failed check then left the Xvfb behind, and its display taken failed every later run. */
async function end(run: Bun.Subprocess): Promise<void> {
  run.kill("SIGTERM");
  if (!(await until(() => run.exitCode !== null || run.signalCode !== null, 5_000))) run.kill("SIGKILL");
}

const envOf = (dir: string) => Object.fromEntries(readFileSync(join(dir, "env.txt"), "utf8").split("\n").filter(Boolean).map((line) => [line.slice(0, line.indexOf("=")), line.slice(line.indexOf("=") + 1)]));

describe("embed gate run.sh", () => {
  test.skipIf(!usable)("LINEA_GATE_PLACE=own alone never skips the guards", () => {
    const out = mkdtempSync(join(tmpdir(), "gate-out-"));
    const dir = examples(0);
    const run = Bun.spawnSync(["bash", RUN, out], {
      env: { ...process.env, LINEA_GATE_PLACE: "own", LINEA_GATE_EXAMPLES: dir, DISPLAY: process.env.DISPLAY ?? ":0" },
    });
    expect(run.exitCode).toBe(2);
    expect(run.stderr.toString()).toContain("LINEA_GATE_PLACE=own outside run.sh's own place");
    // Refused before anything started: the gate app never ran.
    expect(existsSync(join(dir, "env.txt"))).toBe(false);
  });

  test.skipIf(!usable)("a SIGTERM ends the run and its own Xvfb", async () => {
    const out = mkdtempSync(join(tmpdir(), "gate-out-"));
    const dir = examples(60);
    const run = Bun.spawn(["bash", RUN, out], { env: { ...process.env, LINEA_GATE_EXAMPLES: dir, DISPLAY_NUM: "187" }, stdout: "ignore", stderr: "pipe" });
    try {
      // The stand-in app started: the inner run accepted the place the outer one made.
      expect(await until(() => existsSync(join(dir, "env.txt")) && readFileSync(join(dir, "env.txt"), "utf8").includes("DISPLAY="), 15_000)).toBe(true);
      const env = envOf(dir);
      const xvfb = xvfbOn(187);
      expect({ display: env.DISPLAY, xvfb: xvfb !== null && alive(xvfb), sound: env.PULSE_SERVER }).toEqual({ display: ":187", xvfb: true, sound: "unix:/nonexistent" });
      const app = Number(Bun.spawnSync(["pgrep", "-f", `^/bin/sh ${dir}/embed_gate`]).stdout.toString().trim());
      expect(alive(app)).toBe(true);
      run.kill("SIGTERM");
      expect(await run.exited).toBe(143);
      // Its Xvfb and the inner run (here the stand-in app) are gone.
      expect(await until(() => !alive(xvfb!) && !alive(app), 5_000)).toBe(true);
    } finally {
      await end(run);
    }
  }, 30_000);

  test.skipIf(!usable)("the end of the gate ends its own Xvfb", async () => {
    const out = mkdtempSync(join(tmpdir(), "gate-out-"));
    const dir = examples(1);
    const run = Bun.spawn(["bash", RUN, out], { env: { ...process.env, LINEA_GATE_EXAMPLES: dir, DISPLAY_NUM: "188" }, stdout: "ignore", stderr: "pipe" });
    try {
      expect(await until(() => existsSync(join(dir, "env.txt")), 15_000)).toBe(true);
      const xvfb = xvfbOn(188);
      expect(xvfb).not.toBeNull();
      expect(await run.exited).toBe(0);
      expect(await until(() => !alive(xvfb!), 5_000)).toBe(true);
    } finally {
      await end(run);
    }
  }, 30_000);

  test.skipIf(!usable)("a test that gives up on a run leaves no Xvfb behind", async () => {
    const out = mkdtempSync(join(tmpdir(), "gate-out-"));
    const run = Bun.spawn(["bash", RUN, out], { env: { ...process.env, LINEA_GATE_EXAMPLES: examples(60), DISPLAY_NUM: "189" }, stdout: "ignore", stderr: "pipe" });
    try {
      expect(await until(() => xvfbOn(189) !== null, 15_000)).toBe(true);
    } finally {
      await end(run);
    }
    expect(await until(() => xvfbOn(189) === null, 5_000)).toBe(true);
  }, 30_000);
});
