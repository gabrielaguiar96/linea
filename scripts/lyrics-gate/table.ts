// The numbers of one run of `lyrics_gate`, in the words of docs/spikes/lyrics-gate/README.md.
export type Row = {
  id: string; kind: string; holdout: boolean; title: string; artist: string; song: string | null; by: string | null;
  verdict: string; like: number | null; origin: string; foundTitle: string | null; foundArtist: string | null;
  synced: boolean | null; timing: string | null; sameLength: boolean | null; lit?: boolean | null; lengthMs: number; catalogMs: number | null;
  identity: string; failed: boolean; elapsedMs: number;
};

/** What the person sees of the lyrics of a track. */
export function outcome(row: Row): string {
  if (row.verdict !== "certa") return row.verdict;
  if (!row.synced || row.lit === false) return "certa, sem destacar verso";
  return row.sameLength ? "certa, tempo da mesma gravação" : "certa, tempo de outra gravação";
}

/** The pairs of tracks of different songs that the app would take for one, one after the other. */
export function confused(rows: Row[]): [Row, Row][] {
  const song = (row: Row) => `${row.song ?? row.title}|${row.by ?? row.artist}`.toLowerCase();
  return rows.flatMap((one, i) => rows.slice(i + 1).filter((other) => other.identity === one.identity && song(other) !== song(one)).map((other) => [one, other] as [Row, Row]));
}

const ORDER = [
  "certa, tempo da mesma gravação", "certa, sem destacar verso", "certa, tempo de outra gravação", "certo não ter", "nenhuma, havendo", "a conferir", "de outra música",
];

export function table(rows: Row[]): string {
  const share = (some: Row[], of: Row[]) => `${some.length} (${((100 * some.length) / (of.length || 1)).toFixed(0)}%)`;
  const kept = rows.filter((row) => row.holdout);
  const lines = ["| desfecho | todas | reservadas |", "|---|---|---|"];
  for (const what of ORDER) lines.push(`| ${what} | ${share(rows.filter((r) => outcome(r) === what), rows)} | ${share(kept.filter((r) => outcome(r) === what), kept)} |`);
  const pairs = confused(rows);
  lines.push("", `Pares de músicas diferentes tomados pela mesma: ${pairs.length}${pairs.map(([a, b]) => ` (${a.id}, ${b.id})`).join("")}`, "");
  for (const row of rows.filter((r) => !["certa", "certo não ter"].includes(r.verdict)))
    lines.push(`- ${row.id} ${row.verdict} (${row.like ?? "-"}): «${row.title}» / «${row.artist}» → ${row.origin} «${row.foundTitle ?? ""}» / «${row.foundArtist ?? ""}»`);
  return lines.join("\n");
}
