// SPIKE: the rehearsals, one after the other, on a CI machine's macOS or Windows (the app's window opens): no YouTube.
//   LINEA_ALLOW_WINDOWS=1 bun scripts/spikes/page-audio/rehearse-ci.ts OUT_DIR
import { mkdirSync } from "node:fs";
import { join } from "node:path";

const out = process.argv[2];
mkdirSync(out, { recursive: true });
const root = join(import.meta.dir, "../../..");
const fake = "http://127.0.0.1:19311";
const server = Bun.spawn(["bun", join(import.meta.dir, "serve.ts"), "19311"], { stdout: "inherit", stderr: "inherit" });
while (!(await fetch(fake).then((r) => r.ok, () => false))) await Bun.sleep(300);
const env = {
  ...process.env, LINEA_CONTROL_PORT: "19310", LINEA_YTMUSIC_URL: fake, LINEA_LRCLIB_URL: fake, LINEA_NETEASE_URL: fake, LINEA_INNERTUBE_URL: fake,
  LINEA_SPIKE_REHEARSAL: "1", LINEA_SPIKE_PAGE_SCRIPT: join(import.meta.dir, "observe.js"),
};
for (const n of [1, 2, 3, 4, 5, 6, 7]) {
  const more = n === 1 ? ["bulk:4:65536", "bulk:4:262144", "bulk:4:1048576"] : [];
  console.log(`=== rehearsal ${n}`);
  const run = Bun.spawn(["bun", "scripts/run-app.ts", "bun", "scripts/spikes/page-audio/run.ts", join(out, `r${n}.json`), `choose:rehearsal-${n}:60`, "until:5:25", "sleep:1", ...more], { cwd: root, env, stdout: "inherit", stderr: "inherit" });
  const limit = setTimeout(() => run.kill(), 120_000);
  console.log(`=== rehearsal ${n} exit ${await run.exited}`);
  clearTimeout(limit);
}
server.kill();
