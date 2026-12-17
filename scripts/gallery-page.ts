// The page for the owner: one row per screen, with the dark shot, the light shot and the mockup's frame
// beside them (a crop of the whole sheet by `background-position`), so the comparison is made by looking.
// Written by scripts/snapshots.ts next to the PNGs; nothing here opens a browser.

export type MockupFrame = { sheet: "lote1" | "lote2"; x: number; y: number; width: number; height: number } | { none: string };

// Pixels of the sheets' own PNGs (docs/specs/assets/2026-12-16-redesenho/lote1.png, 728 × 1670, and
// lote2.png, 728 × 2086). Each key is a shot's name (`SHOTS[i].name ?? .fixture`). A shot points to the
// frame that draws the same surface in the same state (spec 5.2: the search is lote 2 frame 7 wherever it
// opens, the YouTube panel below the video, queue or lyrics, is frame 6); when only the content changes (a long title, no
// cover, right-to-left lyrics, the aux line, a short window, the idle bar) it points to the frame of the same surface.
// Spec 5.2(1): "lote 1, quadro da direita" (the one with the top bar, title and transport). The left drawing,
// "sem o mouse (só a letra)", is the anti-objective of spec 2 and is never the reference (gallery-page.test.ts pins it).
const COLUMN = { sheet: "lote1", x: 346, y: 31, width: 323, height: 510 } as const;
const WIDE = { sheet: "lote1", x: 8, y: 586, width: 697, height: 476 } as const;
const BAR = { sheet: "lote1", x: 8, y: 1107, width: 374, height: 61 } as const;
const IDLE = { sheet: "lote1", x: 8, y: 1213, width: 272, height: 449 } as const;
const NO_LYRICS = { sheet: "lote1", x: 295, y: 1213, width: 272, height: 449 } as const;
const YT_BESIDE = { sheet: "lote2", x: 8, y: 48, width: 684, height: 334 } as const;
const YT_BELOW = { sheet: "lote2", x: 8, y: 444, width: 385, height: 518 } as const;
const SEARCH = { sheet: "lote2", x: 405, y: 444, width: 281, height: 518 } as const;
const RESOLVING = { sheet: "lote2", x: 8, y: 1024, width: 179, height: 246 } as const;
const UNSYNCED = { sheet: "lote2", x: 384, y: 1024, width: 179, height: 246 } as const;
const INSTRUMENTAL = { sheet: "lote2", x: 8, y: 1279, width: 179, height: 246 } as const;
const YT_LOADING = { sheet: "lote2", x: 8, y: 1587, width: 291, height: 235 } as const;
const YT_BLOCKED = { sheet: "lote2", x: 308, y: 1587, width: 291, height: 235 } as const;
const SYNC_DONE = { sheet: "lote2", x: 8, y: 1831, width: 179, height: 247 } as const;

export const MOCKUP_FRAMES: Record<string, MockupFrame> = {
  "playing-column": COLUMN,
  "playing-resolving": RESOLVING,
  "playing-unsynced": UNSYNCED,
  "playing-instrumental": INSTRUMENTAL,
  "playing-words": COLUMN,
  "playing-syncing": COLUMN,
  "playing-sync-done": SYNC_DONE,
  "playing-aux": COLUMN,
  "playing-nocover": COLUMN,
  "playing-long": COLUMN,
  "playing-rtl": COLUMN,
  "playing-search": SEARCH,
  "playing-wide": WIDE,
  "playing-wide-syncing": WIDE,
  "playing-wide-long": WIDE,
  "playing-wide-short": WIDE,
  "playing-wide-search": SEARCH,
  "playing-auto-650": COLUMN,
  "playing-auto-700": COLUMN,
  "playing-auto-760": WIDE,
  dock: BAR,
  "dock-long": BAR,
  "dock-wide": BAR,
  "dock-idle": BAR,
  idle: IDLE,
  "idle-search": SEARCH,
  nolyrics: NO_LYRICS,
  "nolyrics-stalled": NO_LYRICS,
  "nolyrics-retrying": NO_LYRICS,
  "nolyrics-nocover": NO_LYRICS,
  "nolyrics-search": SEARCH,
  "youtube-beside-lyrics": YT_BESIDE,
  "youtube-beside-lyrics-810": YT_BESIDE,
  "youtube-below-lyrics": YT_BELOW,
  "youtube-below-lyrics-799": YT_BELOW,
  "youtube-lyrics-unsynced": YT_BESIDE,
  "youtube-lyrics-syncing": YT_BESIDE,
  "youtube-sync-done": YT_BESIDE,
  "youtube-loading": YT_LOADING,
  "youtube-failed": YT_BLOCKED,
  "youtube-blocked": YT_BLOCKED,
  "youtube-min": YT_BELOW,
  "youtube-lyrics-resolving": YT_BESIDE,
  "youtube-nolyrics": YT_BESIDE,
  "youtube-lyrics-stalled": YT_BESIDE,
  "youtube-lyrics-retrying": YT_BESIDE,
  "youtube-long": YT_BESIDE,
  "youtube-beside-search": SEARCH,
  "youtube-beside-queue": YT_BELOW,
  "youtube-below-search": SEARCH,
  "youtube-below-queue": YT_BELOW,
  "youtube-below-search-min": SEARCH,
  "youtube-queue-empty": YT_BELOW,
  "youtube-search-searching": SEARCH,
  "youtube-search-nothing": SEARCH,
  "youtube-search-offline": SEARCH,
  "youtube-search-changed": SEARCH,
};

const escapeHtml = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** The HTML: a row per screen, in the order the shots come, with the dark and the light capture and the frame. */
export function galleryPage(shots: { name: string; tone: string; file: string; width?: number }[], frames: Record<string, MockupFrame>): string {
  const names = [...new Set(shots.map((shot) => shot.name))];
  const rows = names.map((name) => {
    const captures = shots
      .filter((shot) => shot.name === name)
      .map(
        (shot) =>
          `<figure><img src="${escapeHtml(shot.file)}"${shot.width ? ` width="${shot.width}"` : ""} alt="${escapeHtml(name)} (${escapeHtml(shot.tone)})"><figcaption>${escapeHtml(shot.tone === "dark" ? "escuro" : "claro")}</figcaption></figure>`,
      )
      .join("\n      ");
    const frame = frames[name];
    const mockup = !frame
      ? `<p class="none">sem quadro registrado</p>`
      : "none" in frame
        ? `<p class="none">${escapeHtml(frame.none)}</p>`
        : `<div class="frame" style="width:${frame.width}px;height:${frame.height}px;background-image:url(${frame.sheet}.png);background-position:-${frame.x}px -${frame.y}px"></div>`;
    return `  <section>
    <h2>${escapeHtml(name)}</h2>
    <div class="row">
      ${captures}
      <figure>${mockup}<figcaption>desenho</figcaption></figure>
    </div>
  </section>`;
  });
  return `<!doctype html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<title>Linea: galeria do redesenho</title>
<style>
  body { margin: 0; padding: 24px; background: #111; color: #ddd; font: 14px/1.4 system-ui, sans-serif; }
  h1 { font-size: 20px; }
  h2 { font-size: 15px; margin: 32px 0 8px; font-weight: 600; }
  .row { display: flex; gap: 24px; align-items: flex-start; flex-wrap: wrap; }
  figure { margin: 0; }
  figcaption { margin-top: 4px; font-size: 12px; color: #888; }
  img { display: block; max-width: none; }
  .frame { background-repeat: no-repeat; }
  .none { max-width: 260px; margin: 0; color: #aaa; font-style: italic; }
</style>
</head>
<body>
<h1>Galeria do redesenho: a captura ao lado do desenho</h1>
${rows.join("\n")}
</body>
</html>
`;
}
