// SPIKE: the numbers of docs/spikes/ytmusic/audio-da-pagina.md, out of what run.ts wrote.   bun report.ts FILE.json…
const f1 = (x: number | null | undefined) => (x == null ? "-" : x.toFixed(1));
for (const file of process.argv.slice(2)) {
  const run = await Bun.file(file).json();
  const { events, streams } = run;
  console.log(`\n# ${file.split("/").at(-1)}`);
  // One row per song asked for, whatever its media sources: what its appends cover, by the packets' own times.
  const looks = events.filter((e: any) => e.kind === "tick" || e.kind === "change");
  for (const stream of streams) {
    const start = looks.find((e: any) => e.on === stream.source && e.state !== null && (e.onS ?? 0) > 0);
    const born = events.find((e: any) => e.kind === "source" && e.source === stream.source)?.t;
    const from = start ? start.onS : 0;
    const adHere = looks.some((e: any) => e.on === stream.source && e.ad);
    const cover = (t: number) => stream.appends.filter((a: any) => a.t <= t && a.span).reduce((to: number, a: any) => Math.max(to, a.span[1]), 0);
    const first = stream.appends.find((a: any) => a.span);
    const t0 = start ? start.t - (start.onS - Math.floor(from)) * 1000 : 0;
    const at = [1, 5, 10, 30, 60].map((s) => {
      const t = t0 + s * 1000;
      const look = looks.findLast((e: any) => e.t <= t && e.on === stream.source);
      return look && looks.some((e: any) => e.on === stream.source && e.t >= t) ? `${s}s:+${f1(cover(t) - look.onS)}` : `${s}s:-`;
    });
    const has15 = stream.appends.find((a: any) => a.span && a.span[1] >= (first?.span[0] ?? 0) + 15);
    console.log(`source ${stream.source} ${adHere ? "AD" : "song"} of ${stream.of}: ${stream.appends.length} appends, ${(stream.bytes / 1e6).toFixed(2)} MB, ${JSON.stringify(stream.placed.runs.map((r: number[]) => r.map((x) => +x.toFixed(2))))}, starts ${stream.starts}, offsets ${[...new Set(stream.appends.map((a: any) => a.offsetS))]}`);
    console.log(`   source→first audio ${f1(first?.t - born)} ms, →15 s of it ${f1(has15?.t - born)} ms, sounds at ${f1(start?.t - born)} ms; ahead ${at.join(" ")}; last append ${f1((stream.appends.at(-1).t - t0) / 1000)} s after the sound began`);
  }
  // What the player said when the buffer was made, before a byte of it: against what it turned out to be.
  for (const e of events.filter((e: any) => e.kind === "buffer" && e.mime.startsWith("audio/"))) {
    const later = looks.find((l: any) => l.on === e.source && (l.onS ?? 0) > 0);
    console.log(`buffer ${e.buffer} source ${e.source}: said ${e.id} ad=${e.ad} on=${e.on}; was ${later?.id} ad=${later?.ad}`);
  }
  // While a source stays attached, does the ad flag change under it?
  for (const stream of streams) {
    const own = looks.filter((e: any) => e.on === stream.source);
    own.forEach((e: any, i: number) => i > 0 && (e.ad !== own[i - 1].ad || e.id !== own[i - 1].id) && console.log(`flips on source ${stream.source} at ${(e.t / 1000).toFixed(2)}s: id ${own[i - 1].id}→${e.id} ad ${own[i - 1].ad}→${e.ad} state ${e.state} @${e.onS}`));
  }
  // How much of each song is loaded, by how long it has sounded; and the clock of the player against the packets'.
  for (const stream of streams) {
    const start = looks.find((e: any) => e.on === stream.source && (e.onS ?? 0) > 0);
    if (!start || start.ad) continue;
    const points = [];
    for (const part of [0.25, 0.5, 0.75, 1]) {
      const need = part * (start.durationS ?? 0);
      const got = stream.appends.find((a: any) => a.span && a.span[1] >= need - 0.1);
      points.push(`${part * 100}%: ${got ? ((got.t - start.t) / 1000).toFixed(1) + "s" : "-"}`);
    }
    console.log(`loaded, source ${stream.source} (${start.durationS}s):`, points.join(" "));
    console.log(`   by append: ${stream.appends.filter((a: any, i: number, all: any[]) => a.span && (i === all.length - 1 || !all[i + 1].span || all[i + 1].t - a.t > 1000)).map((a: any) => `${((a.t - start.t) / 1000).toFixed(1)}s→${a.span[1].toFixed(0)}`).join(" ")}`);
  }
  const appends = events.filter((e: any) => e.kind === "append" && e.n);
  const costs = appends.map((e: any) => e.copyMs).sort((a: number, b: number) => a - b);
  const sizes = appends.map((e: any) => e.bytes).sort((a: number, b: number) => a - b);
  console.log(`copies ${costs.length}, median ${costs[costs.length >> 1]} ms, worst ${costs.at(-1)} ms, sum ${costs.reduce((a: number, b: number) => a + b, 0).toFixed(1)} ms; append bytes median ${sizes[sizes.length >> 1]} max ${sizes.at(-1)}; held at most ${run.facts?.peakBytes}`);
  const heard = (e: any) => !e.ad;
  console.log("waiting", events.filter((e: any) => e.kind === "waiting").map((e: any) => `${(e.t / 1000).toFixed(1)}s src${e.on} @${e.onS}${heard(e) ? "" : " ad"}`).join(" | "));
  console.log("threw", events.filter((e: any) => e.kind.endsWith("-threw")).length, "encrypted", events.filter((e: any) => e.kind === "encrypted").length, "keys", looks.some((e: any) => e.protectedMedia), "abort", events.filter((e: any) => e.kind === "abort").length, "remove", JSON.stringify(events.filter((e: any) => e.kind === "remove").map((e: any) => [e.buffer, +e.fromS?.toFixed(1), e.toS && +e.toS.toFixed(1)]).slice(0, 12)), "changeType", events.filter((e: any) => e.kind === "changeType").length);
  for (const u of run.uses.filter((_: unknown, i: number) => i % Math.ceil(run.uses.length / 12) === 0)) console.log(`   ${u.t}s pss ${u.pssMb} page ${u.pagePssMb} cpu app ${u.appCpuS} page ${u.pageCpuS}`);
  console.log("steps", run.steps.map((s: any) => `${s.t}:${s.step}`).join("  "));
}
