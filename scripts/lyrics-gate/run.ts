// Measures how many tracks of the sample get their own lyrics (docs/spikes/lyrics-gate/README.md).
//   bun scripts/lyrics-gate/run.ts <lyrics_gate binary> <dir of the kept answers> <out.jsonl> [--offline] [--blind | --blind-2 | --writing]
// It runs until every question has its answer kept, so that no miss is the network's, and counts only the last run.
import { readFileSync } from "node:fs";
import { serveSources } from "./sources";
import { table, type Row } from "./table";

const [binary, dir, out, ...flags] = process.argv.slice(2);
if (!binary || !dir || !out) {
  console.error("usage: bun scripts/lyrics-gate/run.ts <lyrics_gate> <kept answers> <out.jsonl> [--offline] [--blind | --blind-2 | --writing]");
  process.exit(2);
}
const sample = flags.includes("--writing") ? "writing" : flags.includes("--blind-2") ? "blind-2" : flags.includes("--blind") ? "blind" : "tracks";
const tracks = new URL(`../../docs/spikes/lyrics-gate/${sample}.json`, import.meta.url).pathname;
const sources = serveSources(dir, flags.includes("--offline"));
for (let turn = 1; ; turn++) {
  sources.counts.asked = sources.counts.refused = 0;
  const run = Bun.spawn([binary, tracks, sources.url, out], { stdout: "inherit", stderr: "inherit" });
  if ((await run.exited) !== 0) process.exit(1);
  await sources.idle();
  const rows: Row[] = readFileSync(out, "utf8").trim().split("\n").map((line) => JSON.parse(line));
  const failed = rows.filter((row) => row.failed).length;
  console.error(`run ${turn}: ${sources.counts.asked} asked, ${sources.counts.refused} with no answer, ${failed} tracks without all of theirs`);
  if ((sources.counts.asked === 0 && failed === 0) || flags.includes("--offline")) {
    // That sample has no references: what counts is which text each version chose (`text`), read by a person.
    console.log(sample === "writing" ? `${rows.length} texts in ${out}` : table(rows));
    break;
  }
  if (turn === 12) {
    console.error("a source still gives no answer; nothing is counted");
    process.exit(1);
  }
}
sources.stop();
