#!/usr/bin/env bun
// What of the extension's gate only a person's Mac can say (docs/spikes/extension-gate.md): where the video is on a Retina
// screen, full screen, and the names the system shows for the real YouTube, which takes CI's machines for robots. One command,
// about 5 minutes, silent; it takes the screen meanwhile, so the machine's owner runs it, knowingly:
//
//   LINEA_ALLOW_WINDOWS=1 bun scripts/extension/owner-mac.ts <extension-gate run id> [out dir]
//
// The gate's binaries come from that run (`gate-bin-macos`, with `gh`); the browser is a Chrome for Testing for the first
// part and the Mac's own Chrome for the second, both with a new profile that goes at the end: no account, no history, and the
// person's own Chrome is not touched. The Terminal needs the leave to record the screen, which macOS asks for the first time.
// Before it: Linea's own window hidden (it is always on top, and would cover what is measured) and any music paused (the
// second part reads what the system says plays). What the person's account changes (names in another language, no ads) is
// not measured here.
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [source, outArg] = process.argv.slice(2);
if (process.platform !== "darwin" || !/^\d+$/.test(source ?? "") || process.env.LINEA_ALLOW_WINDOWS !== "1") {
  console.error("usage, on a Mac: LINEA_ALLOW_WINDOWS=1 bun scripts/extension/owner-mac.ts <extension-gate run id> [out dir]");
  process.exit(2);
}
const root = resolve(import.meta.dir, "../..");
const out = resolve(outArg ?? join(root, "shots/extension-gate-mac"));
const work = mkdtempSync(join(tmpdir(), "linea-gate-mac-"));
const bin = join(work, "bin");

function sh(argv: string[], env: Record<string, string> = {}): number {
  return Bun.spawnSync(argv, { cwd: root, env: { ...process.env, ...env }, stdin: "inherit", stdout: "inherit", stderr: "inherit" }).exitCode;
}
function must(argv: string[]): void {
  if (sh(argv) !== 0) throw new Error(`${argv.join(" ")} failed`);
}

let failed = 0;
try {
  mkdirSync(bin);
  mkdirSync(out, { recursive: true });
  must(["bun", "install", "--frozen-lockfile"]);
  must(["gh", "run", "download", source, "-n", "gate-bin-macos", "-D", work]);
  must(["tar", "-xzf", join(work, "gate-bin-macos.tgz"), "-C", bin]);
  const testing = Bun.spawnSync(["sh", "scripts/extension/chrome-for-testing.sh", join(work, "chrome")], { cwd: root, stderr: "inherit" });
  if (testing.exitCode !== 0) throw new Error("no Chrome for Testing");
  const CHROME = testing.stdout.toString().trim().split("\n").at(-1)!;
  console.log("\n1 of 2: windows open and move by themselves for about a minute. Leave the mouse and the keyboard alone.\n");
  if (sh(["bun", "test", "tests/extension/attach.e2e.test.ts"], { CHROME, LINEA_EXTENSION_GATE: "1", LINEA_GATE_OUT: join(out, "gate.jsonl"), LINEA_ATTACH_GATE: join(bin, "attach_gate") }) !== 0) failed += 1;
  console.log("\n2 of 2: 8 videos of YouTube, one after the other, silent.\n");
  const real = { CHROME: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", LINEA_CHROME_BRANDED: "1", LINEA_GATE_CLIPS: "8", LINEA_GATE_MUTED: "1", LINEA_PROBE: join(bin, "probe"), LINEA_MEDIAREMOTE_DIR: join(bin, "mra") };
  if (sh(["bun", "scripts/extension/measure-youtube.ts", out], real) !== 0) failed += 1;
} catch (error) {
  console.error(`owner-mac.ts: ${error instanceof Error ? error.message : error}`);
  failed += 1;
} finally {
  rmSync(work, { recursive: true, force: true });
}
console.log(`\n${failed === 0 ? "Both parts ended." : `${failed} part(s) failed: the numbers are kept all the same.`} The numbers are in ${out}`);
process.exit(failed === 0 ? 0 : 1);
