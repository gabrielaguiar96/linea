// The page for the owner: one row per screen, with the dark shot, the light shot and the mockup's frame
// beside them (a crop of the whole sheet by `background-position`), so the comparison is made by looking.
// Written by scripts/snapshots.ts next to the PNGs; nothing here opens a browser.

/** The mockup sheets, in `docs/specs/assets/2026-12-16-redesenho/` (copied next to the page). */
export const SHEETS = ["lote1", "lote2", "coluna-capa-nitida", "lote3-youtube", "lote3-outras-telas"] as const;
export type Sheet = (typeof SHEETS)[number];
export type FrameRect = { sheet: Sheet; x: number; y: number; width: number; height: number };
/** One frame for both tones, one per tone (a sheet that draws the screen on a dark and on a light cover), or why there is none. */
export type MockupFrame = FrameRect | { dark: FrameRect; light: FrameRect } | { none: string };

// Pixels of the sheets' own PNGs (docs/specs/assets/2026-12-16-redesenho/lote1.png, 728 × 1670,
// lote2.png, 728 × 2086, coluna-capa-nitida.png, 800 × 616, lote3-youtube.png, 728 × 1483, and
// lote3-outras-telas.png, 728 × 1357; lote 3, of 2026-12-23, is the reference of the spec's section 10). Each key is a shot's name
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
const WIDE_700 = { sheet: "lote3-outras-telas", x: 372, y: 507, width: 347, height: 277 } as const;
const IDLE = { sheet: "lote3-outras-telas", x: 8, y: 860, width: 304, height: 285 } as const;
const ATTACHED = { none: "a faixa sobre o vídeo do navegador não está nas folhas" } as const;
const HOME = { none: "o Início está no protótipo clicável, não nas folhas" } as const;
const RATING = { none: "gostei e não gostei estão no desenho aprovado em 2026-12-29, não nas folhas" } as const;
const ONBOARDING = { none: "a primeira abertura está no protótipo animado, não nas folhas" } as const;
const NO_LYRICS = { sheet: "lote3-outras-telas", x: 372, y: 860, width: 304, height: 463 } as const;
const VOLUME = { none: "o volume está no desenho aprovado em 2026-12-27 (abre no lugar), não nas folhas" } as const;
const IMMERSIVE = { none: "o vídeo em uma coluna com a letra nele está no desenho aprovado em 2026-12-29, não nas folhas" } as const;
const CLIP_COLUMN = { none: "o vídeo em uma coluna está no desenho aprovado em 2026-12-29 (letra embaixo), não nas folhas" } as const;
/** The state line of its own and the 528 px window: lote 1's. */
const NO_LYRICS_LINE = { sheet: "lote1", x: 295, y: 1213, width: 272, height: 449 } as const;
const YT_BESIDE = { sheet: "lote3-youtube", x: 8, y: 58, width: 710, height: 355 } as const;
const YT_FIXED = { sheet: "lote3-youtube", x: 8, y: 489, width: 710, height: 444 } as const;
const YT_LARGE = { sheet: "lote3-youtube", x: 8, y: 1008, width: 706, height: 441 } as const;
const YT_MEDIUM = { sheet: "lote3-outras-telas", x: 8, y: 507, width: 348, height: 184 } as const;
const YT_NO_LYRICS = { sheet: "lote3-outras-telas", x: 8, y: 58, width: 710, height: 355 } as const;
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
  "playing-clip-choice-320": COLUMN,
  "playing-clip-choice-360": COLUMN,
  "playing-clip-choice-379": COLUMN,
  "playing-clip-choice-380": COLUMN,
  "playing-clip-choice-400": COLUMN,
  "playing-clip-choice-401": COLUMN,
  "playing-all-buttons-320": COLUMN,
  "playing-all-buttons-360": COLUMN,
  "playing-all-buttons-380": COLUMN,
  "playing-no-choice-320": COLUMN,
  "playing-no-choice-360": COLUMN,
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
  "playing-arabic": COLUMN,
  "playing-first": COLUMN,
  "playing-first-long": COLUMN,
  "playing-first-aux": COLUMN,
  "playing-first-rtl": COLUMN,
  "playing-intro": COLUMN,
  "playing-search": SEARCH,
  "playing-wide": WIDE,
  "playing-wide-arabic": WIDE,
  "playing-wide-syncing": WIDE,
  "playing-wide-long": WIDE,
  "playing-wide-no-artist": WIDE,
  "playing-wide-short": WIDE,
  "playing-wide-first": WIDE,
  "playing-wide-deep": WIDE,
  "playing-wide-deep-960": WIDE,
  "playing-wide-deep-1100": WIDE,
  "playing-wide-deep-712": WIDE_700,
  "playing-wide-search": SEARCH,
  // The regular window's queue: no frame draws it open there; its rows are lote 2's queue (frame 6).
  "playing-queue": YT_BELOW,
  "playing-queue-320": YT_BELOW,
  "playing-queue-360": YT_BELOW,
  "playing-queue-skipped": YT_BELOW,
  "playing-queue-blocked": YT_BELOW,
  "playing-queue-empty": YT_BELOW,
  "playing-wide-queue": YT_BELOW,
  "queue-automatic": YT_BELOW,
  "queue-automatic-wide": YT_BELOW,
  "youtube-queue-automatic": YT_BELOW,
  "queue-automatic-loading": YT_BELOW,
  "queue-automatic-empty": YT_BELOW,
  "queue-automatic-failed": YT_BELOW,
  "queue-automatic-off": YT_BELOW,
  "playing-three-rows": COLUMN,
  "playing-square": COLUMN,
  "playing-wide-1280x800": WIDE,
  "playing-wide-1440x900": WIDE,
  "playing-wide-search-640": SEARCH,
  "playing-wide-queue-640": YT_BELOW,
  "playing-auto-600": COLUMN,
  "playing-auto-640": WIDE_700,
  "playing-auto-700": WIDE_700,
  "playing-auto-760": WIDE,
  dock: BAR,
  "dock-long": BAR,
  "dock-long-words": BAR,
  "dock-long-last": BAR,
  "dock-long-low": BAR,
  "dock-short": BAR,
  "dock-arabic": BAR,
  "dock-320": BAR,
  "dock-360": BAR,
  "dock-rtl-320": BAR,
  "dock-rtl-360": BAR,
  "dock-wide": BAR,
  "dock-instrumental": BAR,
  "dock-idle": BAR,
  attached: ATTACHED,
  "attached-480": ATTACHED,
  "attached-long": ATTACHED,
  "attached-rtl": ATTACHED,
  "attached-words": ATTACHED,
  "attached-instrumental": ATTACHED,
  "attached-loading": ATTACHED,
  // Linea's Home is drawn in the clickable prototype (docs/specs/assets/2026-12-23-youtube-music), not in a sheet.
  home: HOME,
  "home-360": HOME,
  "home-440": HOME,
  "home-1280": HOME,
  "home-820": HOME,
  "home-account-820": HOME,
  "home-360-470": HOME,
  "home-account-360": HOME,
  "home-song-account-360": HOME,
  "home-song": HOME,
  "home-signed-in": HOME,
  "home-found": HOME,
  "home-found-nothing": HOME,
  "home-grid": HOME,
  "home-short": HOME,
  "home-short-440": HOME,
  "home-still-in": HOME,
  "home-menu": HOME,
  "home-menu-out-360": HOME,
  "home-update": HOME,
  "home-update-360": HOME,
  "home-update-ready": HOME,
  "home-still-in-360": HOME,
  "home-list-failed": HOME,
  "home-list-failed-360": HOME,
  "home-queue": YT_BELOW,
  "home-failed": HOME,
  "home-sheet": HOME,
  "home-sheet-failed": HOME,
  "home-sheet-company": HOME,
  "home-consent": HOME,
  "home-consent-sheet": HOME,
  "home-loading": HOME,
  "home-full": HOME,
  "home-full-1000": HOME,
  "home-full-song": HOME,
  "home-full-song-360": HOME,
  "home-short-list-failed": HOME,
  "home-full-update": HOME,
  "home-full-update-ready": HOME,
  "home-full-song-update-ready": HOME,
  "home-full-song-update": HOME,
  "home-full-list-failed": HOME,
  "home-full-song-list-failed": HOME,
  "home-full-still-in": HOME,
  "home-full-song-still-in": HOME,
  "home-words": HOME,
  "home-words-song": HOME,
  "volume-column": VOLUME,
  "volume-column-open": VOLUME,
  "volume-column-320": VOLUME,
  "volume-column-320-open": VOLUME,
  "volume-column-600": VOLUME,
  "volume-column-600-open": VOLUME,
  "volume-wide": VOLUME,
  "volume-wide-open": VOLUME,
  "volume-wide-small": VOLUME,
  "volume-wide-small-open": VOLUME,
  "volume-wide-1440": VOLUME,
  "volume-wide-1440-open": VOLUME,
  "volume-bar": VOLUME,
  "volume-bar-open": VOLUME,
  "volume-bar-360": VOLUME,
  "volume-bar-360-open": VOLUME,
  "volume-clip": VOLUME,
  "volume-clip-open": VOLUME,
  "volume-clip-row": VOLUME,
  "volume-clip-row-open": VOLUME,
  "volume-clip-below": VOLUME,
  "volume-clip-below-open": VOLUME,
  "volume-clip-below-640": VOLUME,
  "volume-clip-below-640-open": VOLUME,
  "volume-clip-column": VOLUME,
  "volume-clip-column-open": VOLUME,
  "volume-clip-column-480": VOLUME,
  "volume-clip-column-480-open": VOLUME,
  "volume-immersive": VOLUME,
  "volume-immersive-open": VOLUME,
  "volume-nolyrics": VOLUME,
  "volume-nolyrics-open": VOLUME,
  "volume-home": VOLUME,
  "volume-home-open": VOLUME,
  "volume-home-360": VOLUME,
  "volume-home-360-open": VOLUME,
  "playing-muted": VOLUME,
  "playing-volume-unasked": VOLUME,
  "playing-volume-unasked-open": VOLUME,
  "playing-no-volume": VOLUME,
  "rate-column-none": RATING,
  "rate-column-liked": RATING,
  "rate-column-leaving": RATING,
  "rate-column-ad": RATING,
  "rate-wide-none": RATING,
  "rate-wide-liked": RATING,
  "rate-wide-leaving": RATING,
  "rate-wide-ad": RATING,
  "rate-clip-none": RATING,
  "rate-clip-liked": RATING,
  "rate-clip-leaving": RATING,
  "rate-clip-ad": RATING,
  "rate-clip-row-none": RATING,
  "rate-clip-row-liked": RATING,
  "rate-clip-row-leaving": RATING,
  "rate-clip-row-ad": RATING,
  "rate-bar-none": RATING,
  "rate-bar-liked": RATING,
  "rate-bar-leaving": RATING,
  "rate-bar-ad": RATING,
  "rate-immersive-liked": RATING,
  "rate-immersive-leaving": RATING,
  "rate-immersive-volume": RATING,
  "rate-immersive-ad": RATING,
  "rate-clipColumn-liked": RATING,
  "rate-clipColumn-leaving": RATING,
  "rate-clipColumn-volume": RATING,
  "rate-clipColumn-ad": RATING,
  "rate-column-320": RATING,
  "rate-wide-small": RATING,
  "rate-nolyrics": RATING,
  "rate-bar-430": RATING,
  "rate-bar-429": RATING,
  "rate-bar-volume": RATING,
  "rate-column-volume": RATING,
  "onboarding-mark": ONBOARDING,
  "onboarding-line": ONBOARDING,
  "onboarding-opens": ONBOARDING,
  "onboarding-two": ONBOARDING,
  "onboarding-one": ONBOARDING,
  "onboarding-bar": ONBOARDING,
  "onboarding-places": ONBOARDING,
  "onboarding-places-one": ONBOARDING,
  "onboarding-places-store": ONBOARDING,
  "onboarding-sheet": ONBOARDING,
  idle: IDLE,
  "idle-extension": IDLE,
  "idle-search": SEARCH,
  "idle-queue": YT_BELOW,
  nolyrics: NO_LYRICS,
  "nolyrics-stalled": NO_LYRICS_LINE,
  "nolyrics-retrying": NO_LYRICS_LINE,
  "nolyrics-nocover": NO_LYRICS,
  "nolyrics-search": SEARCH,
  "nolyrics-queue": YT_BELOW,
  "nolyrics-clip-choice": NO_LYRICS,
  "nolyrics-all-buttons": NO_LYRICS,
  "youtube-beside-lyrics": YT_BESIDE,
  "youtube-beside-lyrics-1100": YT_BESIDE,
  "youtube-beside-lyrics-799": YT_MEDIUM,
  "youtube-beside-lyrics-760": YT_MEDIUM,
  "youtube-beside-lyrics-960x600": YT_FIXED,
  "youtube-beside-lyrics-1280x720": YT_LARGE,
  "youtube-beside-lyrics-1280x800": YT_LARGE,
  "youtube-beside-lyrics-1440x900": YT_LARGE,
  "youtube-beside-first": YT_BESIDE,
  "youtube-beside-deep": YT_LARGE,
  "youtube-beside-deep-960": YT_BESIDE,
  "youtube-beside-deep-1100": YT_BESIDE,
  "youtube-beside-deep-760": YT_MEDIUM,
  "youtube-beside-deep-pill": YT_BESIDE,
  "youtube-below-deep-712": YT_BELOW,
  "youtube-beside-first-long": YT_BESIDE,
  "youtube-above-two": YT_BESIDE,
  "youtube-above-three": YT_BESIDE,
  "youtube-above-two-810": YT_MEDIUM,
  "youtube-above-three-810": YT_MEDIUM,
  "youtube-below-lyrics": YT_BELOW,
  "youtube-below-lyrics-759": YT_BELOW,
  "youtube-lyrics-unsynced": YT_BESIDE,
  "youtube-lyrics-syncing": YT_BESIDE,
  "youtube-lyrics-syncing-percent": YT_BESIDE,
  "youtube-sync-done": YT_BESIDE,
  "youtube-loading": YT_LOADING,
  "youtube-failed": YT_BLOCKED,
  "youtube-consent": YT_BLOCKED,
  "youtube-failed-960x600": YT_FIXED,
  "youtube-blocked": YT_BLOCKED,
  ...Object.fromEntries(
    ["lyrics", "lyrics-480", "lyrics-639", "lyrics-900", "lyrics-624", "ad", "five-rows", "lyrics-syncing", "loading", "failed", "blocked", "lyrics-resolving", "nolyrics", "nolyrics-alone", "lyrics-stalled", "long", "queue"].map((state) => [`clip-column-${state}`, CLIP_COLUMN]),
  ),
  "clip-column-search": SEARCH,
  ...Object.fromEntries(
    ["lyrics", "lyrics-640", "lyrics-1280", "4x3", "9x16", "ad", "ad-queue", "min-tall", "words", "instrumental", "beside-deep", "beside-deep-pill", "lyrics-syncing", "loading", "failed", "blocked", "lyrics-resolving", "nolyrics", "lyrics-unsynced", "lyrics-stalled", "lyrics-retrying", "long", "queue"].map((state) => [`immersive-${state}`, IMMERSIVE]),
  ),
  "immersive-search": SEARCH,
  "youtube-min": YT_BELOW,
  "youtube-min-tall": YT_BELOW,
  "youtube-lyrics-resolving": YT_BESIDE,
  "youtube-nolyrics": YT_NO_LYRICS,
  "youtube-nolyrics-below": YT_NO_LYRICS,
  "youtube-nolyrics-alone": YT_NO_LYRICS,
  "youtube-lyrics-stalled": YT_BESIDE,
  "youtube-lyrics-retrying": YT_BESIDE,
  "youtube-long": YT_BESIDE,
  "youtube-beside-search": SEARCH,
  "youtube-beside-search-760": SEARCH,
  "youtube-beside-queue": YT_BELOW,
  "youtube-beside-queue-760": YT_BELOW,
  "youtube-beside-queue-960": YT_BELOW,
  "youtube-below-search": SEARCH,
  "youtube-below-queue": YT_BELOW,
  "youtube-below-search-min": SEARCH,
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
      text: "As miniaturas da busca e da fila têm 56 px de largura, quadradas na música e 16:9 no clipe, e a linha tem 68 px, por pedido seu de 2026-12-24: a capa aparece inteira e cabem mais músicas.",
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
      text: "Com o vídeo ao lado numa janela estreita, e na lista ao lado da capa a 640 px, o + de cada resultado vai para baixo do texto e o nome do canal some, para o título caber. A 760 px os títulos longos são cortados mais cedo, porque o vídeo mínimo de 480 × 270 (AGENTS.md) com a margem de 16 px do desenho deixa só 248 px para a lista.",
      shot: { name: "youtube-beside-search-760", tone: "dark" },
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
    {
      text: "No lado a lado a 700 px, a capa tem 288 px (256 no desenho) e fica um pouco mais baixa, porque o quadro deixava 22% da altura vazia embaixo e nenhuma faixa pode passar de 10% (seção 10.3).",
      shot: { name: "playing-auto-700", tone: "dark" },
    },
  ],
  decided: [
    {
      text: "Na coluna, o fundo é a própria capa quase nítida sob um degradê que escurece até o bloco de baixo, e o bloco não tem mais a miniatura, como na folha que você aprovou (coluna-capa-nitida.png); a busca, a fila e os estados da letra sobre a coluna têm o mesmo fundo.",
      shot: { name: "playing-column", tone: "dark" },
    },
    {
      text: "O selo diz só \"Sincronizando\", com o anel girando (ou cheio até a porcentagem, quando a sincronia sabe; só na primeira vez, enquanto o modelo baixa, \"Primeira vez: baixando 500 MB\"), e \"✓ Sincronizada\" quando termina; a frase inteira, com a etapa, fica na dica e no nome acessível do selo.",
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
      text: "A janela do modo YouTube abraça o conteúdo: 960 × 480 no tamanho inicial, sem sobra em cima nem embaixo, e a letra usa a altura toda; quando você solta a borda, a outra medida acompanha.",
      shot: { name: "youtube-beside-lyrics", tone: "dark" },
    },
    {
      text: "Quando a janela não pode mudar (tela cheia, maximizada ou de 960 × 600 pedida pelo sistema), os controles descem para baixo do progresso, o vídeo e os textos crescem, e nenhuma faixa vazia passa de 10% da altura.",
      shot: { name: "youtube-beside-lyrics-960x600", tone: "dark" },
    },
  ],
  undrawn: [
    {
      text: "Na barra, um verso que não cabe na primeira fileira continua na segunda, no branco do verso atual; o que cabe tem o próximo ali. As duas fileiras nunca mudam de lugar.",
      shot: { name: "dock-long-last", tone: "dark" },
      frame: { none: "o desenho da barra só tem um verso que cabe" },
    },
    {
      text: "Um item da fila que não toca tem um botão só, \"Remover\", no lugar de ↑ ↓ ✕, e o motivo em poucas palavras.",
      shot: { name: "playing-queue-blocked", tone: "dark" },
      frame: { none: "nenhum quadro desenha um item que não toca" },
    },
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
  <h3>Mudou por decisão sua em 2026-12-17 e 2026-12-23</h3>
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
