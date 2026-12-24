// SPIKE: the measure that is missing on macOS and Windows, with the real YouTube Music. It opens the app's window and plays
// sound: on a person's machine it runs only when that person chooses to (AGENTS.md, rule 4).
//   gh run download <run of spike-page-audio> -n page-audio-<macOS|Windows> -D <dir>
//   LINEA_ALLOW_WINDOWS=1 bun scripts/spikes/page-audio/real-here.ts <dir> <out.json>
// One clip (its start, a change of quality, a jump there and back) and then one song, with the
// window minimized from its 20th second on: two loads, 3 to 6 minutes with the ads. Not covered: the account's own queue.
import { chmodSync } from "node:fs";
import { join, resolve } from "node:path";

const [dir, out] = process.argv.slice(2);
if (!dir || !out) throw new Error("usage: real-here.ts BIN_DIR OUT.json");
const exe = process.platform === "win32" ? ".exe" : "";
const [app, decoder] = [`linea${exe}`, `page_audio${exe}`].map((name) => resolve(dir, name));
if (!exe) for (const file of [app, decoder]) chmodSync(file, 0o755);
const steps = ["choose:B402rKl4bUg:314", "until:12", "quality:tiny", "until:25", "seek:200", "until:205", "seek:30", "until:35", "choose:mdnNqsrjeLY:152", "until:20", "quality:read", "minimize", "until:60"];
const run = Bun.spawn(["bun", "scripts/run-app.ts", "bun", "scripts/spikes/page-audio/run.ts", resolve(out), ...steps], {
  cwd: join(import.meta.dir, "../../.."),
  env: { ...process.env, LINEA_APP_BIN: app, LINEA_SPIKE_DECODER: decoder, LINEA_CONTROL_PORT: "19310", LINEA_SPIKE_PAGE_SCRIPT: join(import.meta.dir, "observe.js") },
  stdout: "inherit",
  stderr: "inherit",
});
if ((await run.exited) === 0) await Bun.spawn(["bun", join(import.meta.dir, "report.ts"), resolve(out)], { stdout: "inherit" }).exited;
