// The page for the owner: one row per screen, with the dark shot, the light shot and the mockup's frame
// beside them (a crop of the whole sheet by `background-position`), so the comparison is made by looking.
// Written by scripts/snapshots.ts next to the PNGs; nothing here opens a browser.

/** The mockup sheets, in `docs/specs/assets/2026-12-16-redesenho/` (copied next to the page). */
export const SHEETS = ["lote1", "lote2", "coluna-capa-nitida"] as const;
export type Sheet = (typeof SHEETS)[number];
export type FrameRect = { sheet: Sheet; x: number; y: number; width: number; height: number };
/** One frame for both tones, one per tone (a sheet that draws the screen on a dark and on a light cover), or why there is none. */
export type MockupFrame = FrameRect | { dark: FrameRect; light: FrameRect } | { none: string };

// Pixels of the sheets' own PNGs (docs/specs/assets/2026-12-16-redesenho/lote1.png, 728 × 1670,
// lote2.png, 728 × 2086, and coluna-capa-nitida.png, 800 × 616). Each key is a shot's name
// (`SHOTS[i].name ?? .fixture`). A shot points to the frame that draws the same surface in the same state
// (spec 5.2: the search is lote 2 frame 7 wherever it opens, the YouTube panel below the video, queue or
// lyrics, is frame 6); when only the content changes (a long title, no cover, right-to-left lyrics, the aux
// line, a short window, the idle bar) it points to the frame of the same surface.
// Spec 5.2(1): the column is coluna-capa-nitida.png (owner, 2026-12-17: the cover nearly sharp behind the
// lyrics, no thumbnail in the bottom block), drawn at 380 × 600 on the dark cover (left) and on the light
// one (right), so each tone is beside its own half. Lote 1's left drawing, "sem o mouse (só a letra)", is
// the anti-objective of spec 2 and is never the reference (gallery-page.test.ts pins it).
const COLUMN = {
  dark: { sheet: "coluna-capa-nitida", x: 10, y: 8, width: 380, height: 600 },
  light: { sheet: "coluna-capa-nitida", x: 410, y: 8, width: 380, height: 600 },
} as const;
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
  "playing-first": COLUMN,
  "playing-first-long": COLUMN,
  "playing-first-aux": COLUMN,
  "playing-first-rtl": COLUMN,
  "playing-intro": COLUMN,
  "playing-search": SEARCH,
  "playing-wide": WIDE,
  "playing-wide-syncing": WIDE,
  "playing-wide-long": WIDE,
  "playing-wide-short": WIDE,
  "playing-wide-first": WIDE,
  "playing-wide-search": SEARCH,
  // The regular window's queue: no frame draws it open there; its rows are lote 2's queue (frame 6).
  "playing-queue": YT_BELOW,
  "playing-wide-queue": YT_BELOW,
  "playing-three-rows": COLUMN,
  "playing-auto-650": COLUMN,
  "playing-auto-700": COLUMN,
  "playing-auto-760": WIDE,
  dock: BAR,
  "dock-long": BAR,
  "dock-wide": BAR,
  "dock-idle": BAR,
  idle: IDLE,
  "idle-search": SEARCH,
  "idle-queue": YT_BELOW,
  nolyrics: NO_LYRICS,
  "nolyrics-stalled": NO_LYRICS,
  "nolyrics-retrying": NO_LYRICS,
  "nolyrics-nocover": NO_LYRICS,
  "nolyrics-search": SEARCH,
  "nolyrics-queue": YT_BELOW,
  "youtube-beside-lyrics": YT_BESIDE,
  "youtube-beside-lyrics-810": YT_BESIDE,
  "youtube-beside-lyrics-960": YT_BESIDE,
  "youtube-beside-first": YT_BESIDE,
  "youtube-beside-first-long": YT_BESIDE,
  "youtube-above-two": YT_BESIDE,
  "youtube-above-three": YT_BESIDE,
  "youtube-above-two-810": YT_BESIDE,
  "youtube-above-three-810": YT_BESIDE,
  "youtube-below-lyrics": YT_BELOW,
  "youtube-below-lyrics-799": YT_BELOW,
  "youtube-lyrics-unsynced": YT_BESIDE,
  "youtube-lyrics-syncing": YT_BESIDE,
  "youtube-lyrics-syncing-percent": YT_BESIDE,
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
  "youtube-beside-search-800": SEARCH,
  "youtube-beside-queue": YT_BELOW,
  "youtube-beside-queue-960": YT_BELOW,
  "youtube-below-search": SEARCH,
  "youtube-below-queue": YT_BELOW,
  "youtube-below-search-min": SEARCH,
  "youtube-queue-empty": YT_BELOW,
  "youtube-search-searching": SEARCH,
  "youtube-search-nothing": SEARCH,
  "youtube-search-offline": SEARCH,
  "youtube-search-changed": SEARCH,
};

/**
 * What still differs from the approved drawings, and why, at the top of the page (spec 6: the owner's
 * approval of the page is the gate). Nothing here is a question: every departure the drawings did not need
 * was fixed, and each one left says its reason. Only what `AGENTS.md` or YouTube ask is called a rule; the
 * owner's decisions are named as the owner's, and today's behaviour, which this work does not change, as such.
 * Then what changed by the owner's decision of 2026-12-17, and what no frame draws. Each note shows its
 * capture next to its frame of the sheets (`frame` when the shot's own one is not the point).
 * `gallery-page.test.ts` checks every shot named is shot and that no note asks anything.
 */
export type DriftNote = { text: string; shot: { name: string; tone: "dark" | "light" }; frame?: MockupFrame };

export type DriftNotes = { kept: DriftNote[]; decided: DriftNote[]; undrawn: DriftNote[] };

export const DRIFT_NOTES: DriftNotes = {
  kept: [
    {
      text: "As miniaturas da busca e da fila têm 128 × 72, maiores que no desenho, porque o YouTube pede pelo menos 120 × 70 para a miniatura que começa a tocar, e você decidiu os 128 × 72 da fila em 2026-12-15.",
      shot: { name: "youtube-below-search", tone: "dark" },
    },
    {
      text: "A busca não separa \"Músicas\" de \"Vídeos\": fica a ordem do YouTube Music (AGENTS.md), e o tipo vem na linha de detalhe.",
      shot: { name: "youtube-beside-search", tone: "dark" },
    },
    {
      text: "Nas linhas estreitas da busca (a coluna e as janelas de 320 px), o \"+\" fica na altura do título e não no meio da linha, porque ao lado da miniatura mínima do YouTube não cabem o \"+\" centrado e a linha de detalhe inteira. Na coluna o detalhe das capturas aparece inteiro; nas janelas de 320 px nem ele cabe, e o nome do canal é cortado com reticências no meio da linha (\"Música · Josh... · 0:20\"), com o tipo e a duração inteiros.",
      shot: { name: "idle-search", tone: "dark" },
    },
    {
      text: "Com o vídeo ao lado numa janela de 800 px, os títulos da busca são cortados mais cedo, porque o vídeo mínimo de 480 × 270 (AGENTS.md) com a margem de 16 px do desenho deixa só 288 px para a lista.",
      shot: { name: "youtube-beside-search-800", tone: "dark" },
    },
    {
      text: "A fila mostra \"Já tocadas\" porque hoje as músicas tocadas continuam nela, e este trabalho não muda isso: ficam numa seção própria e mais apagada, que só aparece quando há alguma; o desenho mostrava uma fila que ainda não tinha tocado nada.",
      shot: { name: "youtube-below-queue", tone: "dark" },
    },
    {
      text: "Carregando, falhou e bloqueado aparecem sob o vídeo, no lugar do artista, e não dentro dele, porque nada pode cobrir o player do YouTube (AGENTS.md).",
      shot: { name: "youtube-loading", tone: "dark" },
    },
    {
      text: "Um vídeo bloqueado não mostra \"Pulando para a próxima da fila…\", porque hoje a fila avança na hora, e este trabalho não muda isso: o recado só fica na tela quando não há próxima.",
      shot: { name: "youtube-blocked", tone: "dark" },
    },
    {
      text: "Bloqueado, o transporte mostra ▶ e não ⏸, porque nada está tocando nem carregando.",
      shot: { name: "youtube-blocked", tone: "light" },
    },
  ],
  decided: [
    {
      text: "Na coluna, o fundo é a própria capa quase nítida sob um degradê que escurece até o bloco de baixo, e o bloco não tem mais a miniatura, como na folha que você aprovou (coluna-capa-nitida.png); a busca, a fila e os estados da letra sobre a coluna têm o mesmo fundo.",
      shot: { name: "playing-column", tone: "dark" },
    },
    {
      text: "O selo diz só \"Sincronizando\", com o anel girando (ou cheio até a porcentagem, quando a sincronia sabe), e \"✓ Sincronizada\" quando termina; a frase inteira, com a etapa, fica na dica e no nome acessível do selo.",
      shot: { name: "youtube-lyrics-syncing", tone: "dark" },
    },
    {
      text: "A barra do topo da janela comum tem o ≡ da fila, que a folha da coluna não desenha: ele abre no lugar da letra a mesma lista da fila do modo YouTube, e tocar um item entra no modo YouTube.",
      shot: { name: "playing-column", tone: "light" },
    },
    {
      text: "Sem nada tocando, o ≡ também está na barra, ao lado da busca do desenho, porque o \"+\" da busca põe na fila mesmo sem música tocando.",
      shot: { name: "idle", tone: "dark" },
    },
    {
      text: "A barra mostra anterior, tocar/pausar, próxima e expandir o tempo todo, onde o desenho tinha só a pausa.",
      shot: { name: "dock", tone: "dark" },
    },
    {
      text: "O selo da sincronia tem uma faixa reservada acima da letra, e a letra não se move quando ele aparece ou some; o desenho da sincronia concluída punha a letra logo abaixo dele.",
      shot: { name: "playing-sync-done", tone: "dark" },
    },
    {
      text: "A linha de cima da atual nunca some: quando ela quebra em duas ou três fileiras, as últimas aparecem no alto da letra, logo acima da atual, e as primeiras somem inteiras, nunca cortadas nem apagadas pelo esmaecimento. Antes, ao lado do vídeo, a linha inteira sumia e a letra parecia caída, como no seu teste de 2026-12-17.",
      shot: { name: "youtube-above-two", tone: "dark" },
    },
    {
      text: "No começo da música, a primeira linha fica no lugar da linha de cima, inteira e fora do esmaecimento, e a segunda já na altura da linha atual, em todas as telas com letra sincronizada: quando a segunda vira a atual, nada rola. Uma primeira linha alta demais para esse lugar começa logo abaixo do esmaecimento, e a segunda sobe até a altura da atual quando chega a vez dela. Antes, a primeira linha descia até a altura da atual com um vão vazio em cima.",
      shot: { name: "youtube-beside-first", tone: "dark" },
    },
    {
      text: "Com o vídeo ao lado, numa janela mais alta que o desenho (a sua, de 960 × 600), o vídeo, a linha de informação e a letra ficam centrados na altura, com a sobra de fundo dividida acima e abaixo; a letra ocupa a mesma faixa do vídeo e da linha de informação. Antes, o vídeo encostava na barra do topo, toda a sobra ficava embaixo dele e a letra descia até o fim da janela.",
      shot: { name: "youtube-beside-lyrics-960", tone: "dark" },
    },
  ],
  undrawn: [
    {
      text: "A linha auxiliar (tradução e romanização, plano 6) tem 0,72× a fonte da linha, três quartos da opacidade dela, peso 500, sem karaokê, e nunca aparece na barra.",
      shot: { name: "playing-aux", tone: "light" },
      frame: { none: "nenhum quadro desenha a linha auxiliar" },
    },
    {
      text: "Uma linha atual muito longa fica inteira, e as vizinhas que não cabem inteiras somem, nunca cortadas.",
      shot: { name: "playing-long", tone: "light" },
      frame: { none: "nenhum quadro desenha uma linha de seis fileiras" },
    },
    {
      text: "A fila da janela comum (o ≡) abre no lugar da letra, como a busca, com as linhas da fila do modo YouTube: a música atual com o equalizador e sem ↑ ↓ ✕, as próximas com as ações e as já tocadas mais apagadas.",
      shot: { name: "playing-queue", tone: "dark" },
      frame: { none: "nenhum quadro desenha a fila aberta na janela comum; as linhas são as do quadro 6 do lote 2" },
    },
  ],
};

const escapeHtml = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** A crop of a sheet, by `background-position`. */
function cropHtml(frame: FrameRect): string {
  return `<div class="frame" style="width:${frame.width}px;height:${frame.height}px;background-image:url(${frame.sheet}.png);background-position:-${frame.x}px -${frame.y}px"></div>`;
}

/**
 * The frame's figures: one crop captioned "desenho", or why there is none; a frame per tone gives the
 * `tone` one alone when asked, else both, each captioned with its tone.
 */
function frameFigures(frame: MockupFrame | undefined, tone?: string): string {
  if (!frame) return `<figure><p class="none">sem quadro registrado</p><figcaption>desenho</figcaption></figure>`;
  if ("none" in frame) return `<figure><p class="none">${escapeHtml(frame.none)}</p><figcaption>desenho</figcaption></figure>`;
  if ("dark" in frame) {
    if (tone === "dark" || tone === "light") return `<figure>${cropHtml(frame[tone])}<figcaption>desenho</figcaption></figure>`;
    return `<figure>${cropHtml(frame.dark)}<figcaption>desenho, escuro</figcaption></figure>
      <figure>${cropHtml(frame.light)}<figcaption>desenho, claro</figcaption></figure>`;
  }
  return `<figure>${cropHtml(frame)}<figcaption>desenho</figcaption></figure>`;
}

type PageShot = { name: string; tone: string; file: string; width?: number };

/** A capture's caption by its cover: the drawings' dark and light, and the generated near-white one. */
const TONE_CAPTIONS: Record<string, string> = { dark: "escuro", light: "claro", white: "capa quase branca", thumbnail: "miniatura 16:9 com áreas brancas" };

/** "O que ainda difere do desenho": each note with its capture and frame, kept, decided and undrawn. */
function driftBlock(shots: PageShot[], frames: Record<string, MockupFrame>, notes: DriftNotes): string {
  const item = (note: DriftNote) => {
    const shot = shots.find((s) => s.name === note.shot.name && s.tone === note.shot.tone);
    const capture = shot
      ? `<figure><img src="${escapeHtml(shot.file)}"${shot.width ? ` width="${shot.width}"` : ""} alt="${escapeHtml(`${note.shot.name} (${note.shot.tone})`)}"><figcaption>${escapeHtml(`${note.shot.name}-${note.shot.tone}`)}</figcaption></figure>`
      : `<p class="none">${escapeHtml(`${note.shot.name}-${note.shot.tone}`)}: fora desta rodada</p>`;
    return `    <li>
      <p>${escapeHtml(note.text)}</p>
      <div class="row">
        ${capture}
        ${frameFigures(note.frame ?? frames[note.shot.name], note.shot.tone)}
      </div>
    </li>`;
  };
  const list = (items: DriftNote[]) => `  <ol class="looks">
${items.map(item).join("\n")}
  </ol>`;
  return `<div class="owner">
  <h2>O que ainda difere do desenho, e por quê</h2>
  <p>Cada diferença que ficou diz o seu motivo. Regra é só o que o AGENTS.md ou o YouTube pedem; o que você decidiu vem como decisão sua, e o que o app já faz hoje vem como o comportamento de hoje, que este trabalho não muda. A captura está ao lado do quadro do desenho.</p>
${list(notes.kept)}
  <h3>Mudou por decisão sua em 2026-12-17</h3>
${list(notes.decided)}
  <h3>O que nenhum quadro desenha</h3>
${list(notes.undrawn)}
</div>`;
}

/**
 * The HTML: what still differs from the drawings ("O que ainda difere do desenho"), then a row per screen,
 * in the order the shots come, with the dark and the light capture and the frame.
 */
export function galleryPage(shots: PageShot[], frames: Record<string, MockupFrame>, notes: DriftNotes = DRIFT_NOTES): string {
  const names = [...new Set(shots.map((shot) => shot.name))];
  const rows = names.map((name) => {
    const captures = shots
      .filter((shot) => shot.name === name)
      .map(
        (shot) =>
          `<figure><img src="${escapeHtml(shot.file)}"${shot.width ? ` width="${shot.width}"` : ""} alt="${escapeHtml(name)} (${escapeHtml(shot.tone)})"><figcaption>${escapeHtml(TONE_CAPTIONS[shot.tone] ?? shot.tone)}</figcaption></figure>`,
      )
      .join("\n      ");
    return `  <section>
    <h2>${escapeHtml(name)}</h2>
    <div class="row">
      ${captures}
      ${frameFigures(frames[name])}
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
  .owner { max-width: 1100px; padding: 16px 20px; border: 1px solid #333; border-radius: 8px; background: #181818; }
  .owner h2 { margin-top: 0; }
  .owner h3 { font-size: 14px; margin: 24px 0 8px; }
  .owner li { margin: 6px 0; }
  .owner .looks > li { margin: 16px 0 24px; }
</style>
</head>
<body>
<h1>Galeria do redesenho: a captura ao lado do desenho</h1>
${driftBlock(shots, frames, notes)}
${rows.join("\n")}
</body>
</html>
`;
}
