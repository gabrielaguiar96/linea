#!/usr/bin/env bun
// What of the extension only a person's Mac can say (docs/spikes/extension-gate.md): where the video is on a Retina screen, full
// screen, the names the system shows for the real YouTube, which takes CI's machines for robots, and the app itself there. It
// takes the screen meanwhile, silent, so the machine's owner runs it, knowingly:
//
//   bun scripts/extension/owner-mac.ts --check <gate run | .tgz> [the same options]    opens nothing: says what is still in the way
//   LINEA_ALLOW_WINDOWS=1 bun scripts/extension/owner-mac.ts <gate run | .tgz> [--app <player run | .tgz>] [--screen-only]
//     [--model <the .gguf a Linea here has>] [--runtime <dir>] [--out <dir>]
//   bun scripts/extension/owner-mac.ts --undo                           what a killed run left goes
//
// 1. A page of this checkout's in a browser that moves by itself, and a green strip over its video: about a minute, the mouse
//    and the keyboard left alone (`tests/extension/attach.e2e.test.ts`).
// 2. 8 videos of the real YouTube, one after the other (`measure-youtube.ts`): 2 to 4 minutes, more with long ads, which play whole.
//    The last one is then loaded again, for how
//    long a page takes to come back. The first anti-bot answer ends it.
// 3. With `--app`: the app and the extension itself on one clip (`youtube-real.ts --extension`), through the page that asks for
//    the person's consent: under a minute, once the speech model is there (504 MB, into `--runtime`, or thrown away at the end;
//    with `--model`, a copy of the one a Linea of this Mac has, which is only read).
//
// The gate's binaries are the `extension-gate` workflow's (`gate-bin-macos`), the app's the `player` workflow's
// (`youtube-bin-macos`); an id is downloaded with `gh`, a .tgz of the same shape is used as it is. The browser is a Chrome for
// Testing of its own, muted, with new profiles and nobody signed in: no browser of the person's is opened, read or changed. All it
// writes is in one folder of /tmp, which goes at the end or at a Ctrl-C, with every process of the run (`leftovers.ts`); the
// numbers stay in `--out`. No question of macOS's comes up: what it needs, the leave to record the screen, is looked at first.
import { existsSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { commitOf, giveModel, isTheModel, pinned } from "./owner-mac-app";
import { inTheWay, screenNow } from "./owner-mac-screen";
import { Run } from "./leftovers";

const USAGE = "usage, on a Mac: [LINEA_ALLOW_WINDOWS=1] bun scripts/extension/owner-mac.ts <gate run | .tgz> [--check] [--app <player run | .tgz>] [--screen-only] [--model <.gguf>] [--runtime <dir>] [--out <dir>], or --undo";
const root = resolve(import.meta.dir, "../..");
const { values: asked, positionals } = parseArgs({
  options: { check: { type: "boolean" }, undo: { type: "boolean" }, "screen-only": { type: "boolean" }, app: { type: "string" }, model: { type: "string" }, runtime: { type: "string" }, out: { type: "string" } },
  allowPositionals: true,
});
function refuse(why: string): never {
  console.error(`owner-mac.ts: ${why}`);
  process.exit(2);
}
if (process.platform !== "darwin") refuse(USAGE);

if (asked.undo) {
  let problems = 0;
  for (const work of Run.left()) {
    const left = await Run.again(work).end();
    problems += left.length;
    console.log([`${work}: ${left.length === 0 ? "gone, with all it ran" : "not all of it is gone"}`, ...left].join("\n  "));
  }
  if (Run.left().length === 0) console.log("Nothing of an earlier run is left.");
  process.exit(problems === 0 ? 0 : 1);
}
const [gate, ...more] = positionals;
if (!gate || more.length > 0) refuse(USAGE);
if (!asked.check && process.env.LINEA_ALLOW_WINDOWS !== "1") refuse("it opens windows: it runs only with LINEA_ALLOW_WINDOWS=1 (`--check` opens none)");
if (Run.left().length > 0) refuse(`an earlier run was killed, or is still going (${Run.left().join(", ")}): \`--undo\` first`);

const out = resolve(asked.out ?? join(root, "shots/owner-mac"));
const mine = Run.start();
const bin = join(mine.work, "gate");
for (const [name, code] of [["SIGINT", 130], ["SIGTERM", 143], ["SIGHUP", 129]] as const) {
  process.on(name, () => {
    console.error(`\nowner-mac.ts: ${name}: everything of this run ends and goes`);
    void mine.end().then((left) => {
      for (const what of left) console.error(`  ${what}`);
      process.exit(code);
    });
  });
}

async function must(argv: string[], quiet = false): Promise<string> {
  const { code, said } = await mine.run(argv, { cwd: root, quiet });
  if (code !== 0) throw new Error(`${argv.slice(0, 4).join(" ")} … ended with ${code}`);
  return said;
}

/** The .tgz `source` is, or names: this checkout's repository keeps it for two weeks. */
async function binaries(source: string, name: string): Promise<string> {
  if (!/^\d+$/.test(source)) return existsSync(source) ? resolve(source) : Promise.reject(new Error(`${source} is not there`));
  await must(["gh", "run", "download", source, "-n", name, "-D", mine.work]);
  return join(mine.work, `${name}.tgz`);
}

/** Whether something plays, by the reader the app has. */
async function playing(): Promise<string | null> {
  const said = await must([join(bin, "probe"), "watch", "2"], true);
  const last = JSON.parse(said.trim().split("\n").at(-1)!) as { nowPlaying: { source: string; playing: boolean } | null };
  return last.nowPlaying?.playing ? last.nowPlaying.source : null;
}

const parts: { name: string; code: number }[] = [];
async function part(name: string, note: string, argv: string[], env: Record<string, string>): Promise<void> {
  console.log(`\n${name}: ${note}\n`);
  parts.push({ name, code: (await mine.run(argv, { cwd: root, env })).code });
}

let failure: string | null = null;
try {
  mkdirSync(bin);
  await must(["tar", "-xzf", await binaries(gate, "gate-bin-macos"), "-C", bin]);
  // `probe` and what it reads the system with are one: it runs from here on.
  process.env.LINEA_MEDIAREMOTE_DIR = join(bin, "mra");
  const app = asked.app ? await binaries(asked.app, "youtube-bin-macos") : null;
  if (app) {
    const folder = join(mine.work, "app");
    mkdirSync(folder);
    await must(["tar", "-xzf", app, "-C", folder]);
    console.log(`The app is of ${commitOf(folder)}; this checkout, the extension's, is at ${(await must(["git", "rev-parse", "HEAD"], true)).trim()}.`);
  }
  const model = app && asked.model ? resolve(asked.model) : null;
  if (model) await isTheModel(model, pinned(root));
  const why = await inTheWay(screenNow(), playing, asked.app ? [17900, 17930, 17931] : [17930]);
  if (why.length > 0) throw new Error(`nothing was opened. First:\n- ${why.join("\n- ")}`);
  if (asked.check) console.log("Nothing is in the way, and nothing was opened.");
  else {
    mkdirSync(out, { recursive: true });
    const chrome = process.env.CHROME ?? (await must(["sh", "scripts/extension/chrome-for-testing.sh", join(mine.work, "chrome")], true)).trim().split("\n").at(-1)!;
    const env = { CHROME: chrome, LINEA_CHROME_BRANDED: "", LINEA_ALLOW_WINDOWS: "1" };
    await part("the screen", "windows open and move by themselves for about a minute. Leave the mouse and the keyboard alone.", ["bun", "test", "tests/extension/attach.e2e.test.ts"], { ...env, LINEA_EXTENSION_GATE: "1", LINEA_GATE_OUT: join(out, "gate.jsonl"), LINEA_ATTACH_GATE: join(bin, "attach_gate") });
    if (!asked["screen-only"]) await part("the names", "8 videos of YouTube, one after the other, silent.", ["bun", "scripts/extension/measure-youtube.ts", out], { ...env, LINEA_GATE_CLIPS: "8", LINEA_GATE_MUTED: "1", LINEA_PROBE: join(bin, "probe") });
    const runtime = resolve(asked.runtime ?? join(mine.work, "runtime"));
    if (model) giveModel(model, runtime);
    if (app) await part("the app", "one clip with the extension itself and Linea's test build, silent.", ["bun", "scripts/youtube-real.ts", app, runtime, "--extension"], { ...env, LINEA_E2E_SHOTS: out });
  }
} catch (error) {
  failure = error instanceof Error ? error.message : String(error);
}
const left = await mine.end();
for (const { name, code } of parts) console.log(`${name}: ${code === 0 ? "done" : `failed (${code})`}`);
if (failure !== null) console.error(`owner-mac.ts: ${failure}`);
if (parts.length > 0) console.log(`The numbers are in ${out}, the failed parts' too.`);
console.log(left.length === 0 ? "Nothing of this run is left on the Mac." : `Left behind:\n- ${left.join("\n- ")}`);
process.exit(failure === null && left.length === 0 && parts.every(({ code }) => code === 0) ? 0 : 1);
