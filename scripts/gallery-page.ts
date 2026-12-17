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
  "playing-search": SEARCH,
  "playing-wide": WIDE,
  "playing-wide-syncing": WIDE,
  "playing-wide-long": WIDE,
  "playing-wide-short": WIDE,
  "playing-wide-search": SEARCH,
  // The regular window's queue: no frame draws it open there; its rows are lote 2's queue (frame 6).
  "playing-queue": YT_BELOW,
  "playing-wide-queue": YT_BELOW,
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
 * What the owner decides on this page, before the merge (spec 6: his approval of the page is the gate). At
 * the top, the departures from the approved drawings that the work left to his look, each with the capture
 * that shows it next to its frame of the sheets (`frame` when the shot's own one is not the point); then
 * the author's choices of spec 8 and the plan's decisions (`docs/plans/2026-12-16-redesenho-visual.md`,
 * "Decisões deste plano"), one line each. Data: `gallery-page.test.ts` checks every shot named is shot.
 */
export type OwnerLook = { text: string; shot: { name: string; tone: "dark" | "light" }; frame?: MockupFrame };

export const OWNER_DECISIONS: { look: OwnerLook[]; author: string[]; plan: string[] } = {
  look: [
    {
      text: "O fundo ficou mais escuro que nos desenhos: o véu é medido pela parte mais clara da capa, para a letra nunca perder contraste numa capa clara. Manter assim ou clarear (o que pede refazer o véu)?",
      shot: { name: "playing-column", tone: "light" },
    },
    {
      text: "Uma linha atual longa, de seis fileiras, empurra as vizinhas para o esmaecimento da borda, onde aparecem pela metade dentro do degradê suave. Este esmaecimento serve, ou prefere outro?",
      shot: { name: "playing-long", tone: "light" },
    },
    {
      text: "Lado a lado, a letra mostra só uma linha anterior acima da atual; o quadro 2 mostra duas. A segunda apareceria como um fiapo cortado no topo. Mostrar mais linhas acima pede mudar a altura da linha atual.",
      shot: { name: "playing-wide", tone: "dark" },
    },
    {
      text: "Sem letra, a sobra de altura fica entre a linha de estado e o progresso: cerca de 110 px, contra cerca de 50 px no desenho (texto sob a capa e controles na margem de baixo, como o mini-player do Apple Music).",
      shot: { name: "nolyrics", tone: "light" },
    },
    {
      text: "A linha auxiliar (tradução e romanização, plano 6) nunca foi desenhada nos lotes: 0,72× a fonte da linha, a opacidade dela × 0,75, peso 500, sem karaokê, nunca na barra (spec 5.1).",
      shot: { name: "playing-aux", tone: "light" },
      frame: { none: "nunca desenhada nos lotes (spec 5.1)" },
    },
  ],
  author: [
    "A letra fica alinhada à esquerda (o dono não reclamou no lote 1, mas também não confirmou com todas as letras).",
    "O selo da sincronia ocupa uma faixa reservada acima da letra, e a letra não pula quando ele aparece ou some.",
    "\"Nada tocando\" usa o formato do mini-player (320 × 528).",
    "Na passagem de 1 para 2 colunas há uma troca com animação curta, não um morph contínuo.",
    "Os textos novos: \"Tocar pelo YouTube\" e \"…e a letra aparece aqui\".",
    "O redesenho vem antes do plano 6, e o plano 6 é reapontado para o código novo.",
    "O contraste mínimo das linhas inativas é 1,6:1.",
    "A barra mostra anterior, pausa/tocar, próxima e expandir o tempo todo; o desenho tinha só a pausa.",
    "Na busca não há seções: fica a ordem do YouTube Music, e o tipo aparece na linha de detalhe.",
    "Os estados do player (carregando, falhou, bloqueado) ficam sob o vídeo, no lugar do artista, não dentro dele.",
    "As miniaturas da busca e da fila ficam em 128 × 72, pela regra do YouTube, maiores que nos desenhos.",
    "A fila mostra as já tocadas numa seção própria, mais apagada.",
    "No YouTube, a janela continua redimensionável e a sobra embaixo é o próprio fundo, sem travar a altura.",
  ],
  plan: [
    "Estados do player: o recado fica no lugar do artista, como hoje; \"vídeo bloqueado\" é a marca do item, e o recado só aparece quando o item atual ficou marcado.",
    "O véu é medido numa grade da capa (16 × 16, ou 16 × 9 no YouTube), e a célula mais clara decide.",
    "\"Tentando de novo\" é a espera do retry_lyrics: um estado só no núcleo (Retrying), e o laço automático continua igual.",
    "\"24 nas janelas pequenas\" virou um piso de 24 para toda letra, com o YouTube embaixo em 24 na janela de 520 como referência.",
    "O progresso do modo YouTube só mostra: buscar posição seria uma quinta mudança de comportamento.",
    "O mínimo do modo YouTube sobe de 480 × 520 para 480 × 536, pela barra de 48 e pelo progresso sob o vídeo.",
    "A fixture playing1col-tall-erro sai: nenhum componente desenha o commandError.",
    "Na fila, um item que não toca escurece só a miniatura; o texto fica inteiro, e o motivo, em laranja, diz por que ele não toca.",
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
const TONE_CAPTIONS: Record<string, string> = { dark: "escuro", light: "claro", white: "capa quase branca" };

/** "Para o dono decidir": each look item with its capture and frame, then the two lists of choices. */
function ownerBlock(shots: PageShot[], frames: Record<string, MockupFrame>, owner: typeof OWNER_DECISIONS): string {
  const looks = owner.look.map((item) => {
    const shot = shots.find((s) => s.name === item.shot.name && s.tone === item.shot.tone);
    const capture = shot
      ? `<figure><img src="${escapeHtml(shot.file)}"${shot.width ? ` width="${shot.width}"` : ""} alt="${escapeHtml(`${item.shot.name} (${item.shot.tone})`)}"><figcaption>${escapeHtml(`${item.shot.name}-${item.shot.tone}`)}</figcaption></figure>`
      : `<p class="none">${escapeHtml(`${item.shot.name}-${item.shot.tone}`)}: fora desta rodada</p>`;
    return `    <li>
      <p>${escapeHtml(item.text)}</p>
      <div class="row">
        ${capture}
        ${frameFigures(item.frame ?? frames[item.shot.name], item.shot.tone)}
      </div>
    </li>`;
  });
  const list = (lines: string[]) => lines.map((line) => `    <li>${escapeHtml(line)}</li>`).join("\n");
  return `<div class="owner">
  <h2>Para o dono decidir</h2>
  <p>O que o trabalho deixou para o seu olhar, cada item com a captura ao lado do desenho:</p>
  <ol class="looks">
${looks.join("\n")}
  </ol>
  <h3>Escolhas do autor (spec, seção 8)</h3>
  <ol>
${list(owner.author)}
  </ol>
  <h3>Decisões do plano</h3>
  <ol>
${list(owner.plan)}
  </ol>
</div>`;
}

/**
 * The HTML: the owner's block ("Para o dono decidir"), then a row per screen, in the order the shots come,
 * with the dark and the light capture and the frame.
 */
export function galleryPage(shots: PageShot[], frames: Record<string, MockupFrame>, owner: typeof OWNER_DECISIONS = OWNER_DECISIONS): string {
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
${ownerBlock(shots, frames, owner)}
${rows.join("\n")}
</body>
</html>
`;
}
