// The script a person runs on their Mac (scripts/extension/owner-mac.ts), on the CI's: whole, stopped halfway, and killed, it
// leaves no process, no folder and no window behind. The part on the real YouTube is not for the CI's machines.
//   LINEA_OWNER_MAC_GATE=<gate-bin-macos.tgz> CHROME=<path> bun test tests/extension/owner-mac.e2e.test.ts
import { describe, expect, test } from "bun:test";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { kept, processes, Run } from "../../scripts/extension/leftovers";

const gate = process.env.LINEA_OWNER_MAC_GATE;
const library = join(homedir(), "Library");
const script = (...args: string[]) =>
  Bun.spawn(["bun", "scripts/extension/owner-mac.ts", ...args], { cwd: resolve(import.meta.dir, "../.."), env: { ...process.env, LINEA_ALLOW_WINDOWS: "1", LINEA_EXTENSION_GATE: "", LINEA_GATE_OUT: "" }, stdin: "ignore", stdout: "pipe", stderr: "inherit" });
const running = () => processes().filter(({ command }) => command.includes("/tmp/linea-mac-"));
/** The browser it opened is there, with the strip's window beside it. */
async function halfway(): Promise<void> {
  for (const from = Date.now(); !["linea-chrome-", "attach_gate"].every((name) => running().some(({ command }) => command.includes(name))); await Bun.sleep(100)) {
    if (Date.now() - from > 60_000) throw new Error(`it opened nothing: ${JSON.stringify(running())}`);
  }
  await Bun.sleep(1_000);
}

describe.if(!!gate)("the script for a person's Mac", () => {
  const out = mkdtempSync(join(tmpdir(), "owner-mac-out-"));
  process.on("exit", () => rmSync(out, { recursive: true, force: true }));
  const nothing = (before: string[]) => {
    expect(running()).toEqual([]);
    expect(Run.left()).toEqual([]);
    expect(kept(library).filter((name) => !before.includes(name))).toEqual([]);
  };

  test("whole_it_measures_and_leaves_nothing", async () => {
    const before = kept(library);
    const going = script(gate!, "--screen-only", "--out", out);
    const said = await new Response(going.stdout).text();
    console.log(said);
    expect(await going.exited).toBe(0);
    expect(existsSync(join(out, "gate.jsonl")) && readFileSync(join(out, "gate.jsonl"), "utf8")).toContain("coordinates-worst");
    nothing(before);
  }, 240_000);

  test("stopped_halfway_it_leaves_nothing", async () => {
    const before = kept(library);
    const going = script(gate!, "--screen-only", "--out", out);
    await halfway();
    const since = Date.now();
    going.kill("SIGINT");
    expect(await going.exited).toBe(130);
    console.log(`stopped: all of it gone in ${Date.now() - since} ms`);
    nothing(before);
  }, 120_000);

  test("killed_it_is_undone_later", async () => {
    const before = kept(library);
    const going = script(gate!, "--screen-only", "--out", out);
    await halfway();
    going.kill("SIGKILL");
    await going.exited;
    expect(running().length).toBeGreaterThan(0);
    // Another run would meet it.
    expect(await script(gate!, "--screen-only", "--out", out).exited).toBe(2);
    expect(await script("--undo").exited).toBe(0);
    nothing(before);
  }, 120_000);
});
