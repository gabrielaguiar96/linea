// Origem: lyric-overlay-plus 346c2e17:src/lib/fixtures.ts (sem as fixtures de fila e busca)
/**
 * Fixture do rig ótico, espelhando `SnapshotRigTests.makePlayingOneColumn`.
 *
 * Existe para a comparação óptica da fase 3 ser maçã-com-maçã. O snapshot
 * `playing1col-dark` / `playing1col-bright` do Swift usa uma capa SINTÉTICA e
 * uma linha atual FIXA; a tela ligada ao que está tocando dá um thumbnail real
 * e uma linha que anda. Comparar as duas imagens não prova nada — então a UI
 * web renderiza o mesmo fixture, e a diferença que sobrar é diferença de
 * implementação, que é o que se quer medir.
 *
 * Só dev: entra por `?fixture=` na URL da janela.
 */

import { instrumentalDisplayLines } from "./instrumental";
import type { PlayerStatus, QueueItem, SearchResult, SyncStatus } from "./state";

export type FixtureLine = {
  id: string;
  text: string;
  timestampMs: number;
  /** Tempo por PALAVRA, para o fixture do karaokê. */
  words?: { text: string; startMs: number; endMs: number }[];
};

/** `SnapshotRigTests.pfbLyricLines` — texto de teste, não letra de ninguém. */
export const PFB_LINES: FixtureLine[] = [
  { id: "l1", text: "I don't wanna talk about it anymore", timestampMs: 0 },
  { id: "l2", text: "We keep the light on down the hall", timestampMs: 3000 },
  { id: "l3", text: "And every word you never said", timestampMs: 6000 },
  { id: "l4", text: "Is louder than it was before", timestampMs: 9000 },
  { id: "l5", text: "So hold me while the night is young", timestampMs: 12000 },
];

/**
 * As capas do rig são `NSGradient(...).draw(in:angle: 60)`. Duas conversões,
 * as duas medidas contra o PNG do rig e não estimadas:
 *
 * 1. **Ângulo.** O do AppKit sai do eixo +x no anti-horário; o do CSS sai do
 *    "para cima" no horário — daí `90 - 60 = 30deg`, e não 60.
 * 2. **Espaço de cor.** `NSColor(calibratedRed:…)` é Generic RGB, gamma 1.8 —
 *    NÃO sRGB. Usar os componentes crus dá uma capa visivelmente mais escura
 *    (#281933 onde o rig tem #362342); estes hexes saem de
 *    `srgb_encode(v ** 1.8)` e batem com o pixel do PNG.
 */
// SVG embutido, e NÃO `linear-gradient` de CSS. A diferença não é cosmética:
// com `background-image` a capa não é uma `<img>`, o `onload` não dispara e
// `sampleEdgeHSB` nunca roda — a coluna de vidro cai no fallback e fica com a
// MESMA cor nas duas capas. Medido em 2026-09-08: (42,43,49) tanto no fixture
// escuro quanto no claro, enquanto o rig nativo dava (103,73,114) e
// (145,122,144). Ou seja, o rig óptico era CEGO para a cor do vidro e nunca
// pegaria uma regressão de tinta. O mesmo degradê, como imagem, acende o
// caminho inteiro.
const DARK_COVER =
  "data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%20width%3D%22600%22%20height%3D%22600%22%3E%3Cdefs%3E%3ClinearGradient%20id%3D%22g%22%20x1%3D%220%22%20y1%3D%221%22%20x2%3D%221%22%20y2%3D%220%22%3E%3Cstop%20offset%3D%220%22%20stop-color%3D%22%23131725%22%2F%3E%3Cstop%20offset%3D%221%22%20stop-color%3D%22%23362242%22%2F%3E%3C%2FlinearGradient%3E%3C%2Fdefs%3E%3Crect%20width%3D%22600%22%20height%3D%22600%22%20fill%3D%22url%28%23g%29%22%2F%3E%3C%2Fsvg%3E";
const BRIGHT_COVER =
  "data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%20width%3D%22600%22%20height%3D%22600%22%3E%3Cdefs%3E%3ClinearGradient%20id%3D%22g%22%20x1%3D%220%22%20y1%3D%221%22%20x2%3D%221%22%20y2%3D%220%22%3E%3Cstop%20offset%3D%220%22%20stop-color%3D%22%23f3f7fd%22%2F%3E%3Cstop%20offset%3D%221%22%20stop-color%3D%22%23e2ebc9%22%2F%3E%3C%2FlinearGradient%3E%3C%2Fdefs%3E%3Crect%20width%3D%22600%22%20height%3D%22600%22%20fill%3D%22url%28%23g%29%22%2F%3E%3C%2Fsvg%3E";

/**
 * O thumb das linhas da fila no fixture: o MESMO degradê da capa escura, como
 * `SVG` embutido. O rig usa o arquivo de capa sintética para as duas coisas;
 * aqui a capa é um `background-image` de CSS, que uma `<img>` não aceita.
 */
export const FIXTURE_THUMB =
  "data:image/svg+xml;utf8," +
  encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96">' +
      '<defs><linearGradient id="g" x1="0" y1="1" x2="1" y2="0">' +
      '<stop offset="0" stop-color="#131725"/><stop offset="1" stop-color="#362242"/>' +
      '</linearGradient></defs><rect width="96" height="96" fill="url(#g)"/></svg>',
  );

/**
 * Miniaturas de vídeo do modo YouTube (16:9), em cores de capa diferentes, para a tinta da
 * superfície e os cartões da fila e da busca terem o que mostrar no rig (plano 5, Task 9).
 */
function videoThumb(from: string, to: string, disc: string): string {
  return (
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180">' +
        `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs>` +
        `<rect width="320" height="180" fill="url(#g)"/><circle cx="210" cy="88" r="52" fill="${disc}"/></svg>`,
    )
  );
}
const THUMB_RED = videoThumb("#8f1d1d", "#3a0a0e", "#d9d4cf");
const THUMB_TEAL = videoThumb("#1d5f63", "#0c2629", "#e8c36a");
const THUMB_GOLD = videoThumb("#a5772a", "#3d2a0c", "#f1ece2");
const THUMB_BLUE = videoThumb("#27408f", "#0d1533", "#9fd3ff");

/** A capa quadrada de uma música (o YouTube Music dá as das músicas, ATV, em 544 × 544). */
function songArt(from: string, to: string, ring: string): string {
  return (
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" width="240" height="240">' +
        `<defs><linearGradient id="g" x1="0" y1="1" x2="1" y2="0"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs>` +
        `<rect width="240" height="240" fill="url(#g)"/><circle cx="120" cy="120" r="70" fill="none" stroke="${ring}" stroke-width="14"/></svg>`,
    )
  );
}
const ART_PINK = songArt("#e0507a", "#4a1030", "#ffd6e2");
const ART_GREEN = songArt("#2f8f5b", "#0e2a1c", "#c9f2d8");

/** `SnapshotRigTests.testPlayingOneColumn_queue` — os mesmos cinco itens. */
const INSTRUMENTAL_LINES: FixtureLine[] = [
  { id: "a", text: "primeira linha", timestampMs: 0 },
  { id: "b", text: "segunda linha", timestampMs: 12_000 },
];

/**
 * O id da linha instrumental é GERADO (`instr-break-<i>-<startMs>`), então tem
 * de sair da mesma função — escrevê-lo à mão é o tipo de constante que envelhece
 * calada e deixa o fixture destacando a linha errada.
 */
const INSTRUMENTAL_CURRENT_ID =
  instrumentalDisplayLines(INSTRUMENTAL_LINES, {
    synced: true,
    approximateTiming: false,
    durationMs: 30_000,
  }).find((line) => line.isInstrumental)?.id ?? "a";

/**
 * Karaokê por palavra. NÃO tem gêmeo no rig do Swift — nenhum snapshot nativo
 * exercita `words`, então este fixture não se compara contra PNG nenhum: ele
 * existe para provar que o caminho `currentWordIndex` → `wordPieces` desenha, e
 * que a linha com palavras ocupa a mesma caixa da linha só-texto.
 */
const WORD_LINES: FixtureLine[] = [
  PFB_LINES[0],
  PFB_LINES[1],
  {
    id: "l3",
    text: "And every word you never said",
    timestampMs: 6_000,
    words: [
      { text: "And", startMs: 6_000, endMs: 6_300 },
      { text: "every", startMs: 6_300, endMs: 6_800 },
      { text: "word", startMs: 6_800, endMs: 7_300 },
      { text: "you", startMs: 7_300, endMs: 7_700 },
      { text: "never", startMs: 7_700, endMs: 8_300 },
      { text: "said", startMs: 8_300, endMs: 9_000 },
    ],
  },
  PFB_LINES[3],
  PFB_LINES[4],
];

export type PfbFixture = {
  name: string;
  cover: string;
  title: string;
  artist: string;
  isPlaying: boolean;
  positionMs: number;
  durationMs: number;
  lines: FixtureLine[];
  currentLineId: string;
  /**
   * Qual SUPERFÍCIE o fixture desenha. A janela do rig manda o tamanho, mas
   * quem escolhe o componente é o App — e no fixture não há `resize` para
   * derivar dele com confiança.
   */
  surface?: "oneColumn" | "twoColumn" | "dock" | "youtube" | "idle";
  /** A letra tem tempo (padrão `true`); sem tempo, nenhuma linha fica destacada. */
  synced?: boolean;
  /** A sincronia pelo áudio em curso (o selo "Sincronizando com o áudio…"); sem ela, nenhuma. */
  sync?: SyncStatus;
  /** A superfície `youtube`: a fila, a aba aberta e a busca, sem rede (o quadro vira um bloco vazio). */
  youtube?: YouTubeFixture;
  /** A barra da janela comum com a busca aberta (e os resultados dados, sem rede). */
  regular?: { query?: string; results?: SearchResult[] };
  /** A capa é uma IMAGEM (`data:`), não um `background-image` de CSS. */
  coverIsImage?: boolean;
  /** Estados da letra, para os snapshots `playing1col-resolving` e afins. */
  lyricsPhase?: "idle" | "resolving" | "found" | "none";
  noLyricsCause?: "track" | "stalled";
  /**
   * O recado de falha de comando. Sem gêmeo no rig do Swift (o nativo não tem
   * recado para comando que falha), então este fixture não se compara contra
   * PNG nenhum: ele existe porque a única outra forma de ver o recado é fazer
   * um comando falhar de verdade, e a injeção de falha por fora não alcança o
   * `invoke` (o módulo do Tauri captura a função no import).
   */
  commandError?: string;
};

export type YouTubeFixture = {
  tab: "lyrics" | "queue" | "search";
  queue: QueueItem[];
  current: number | null;
  status: PlayerStatus;
  query?: string;
  results?: SearchResult[];
};

/** Vídeos de teste (ids de 11 caracteres, canal "Linea E2E"), o mesmo catálogo do e2e. */
const YT_ITEM = (videoId: string, title: string | null, durationMs: number | null, over: Partial<QueueItem> = {}): QueueItem => ({
  videoId,
  title,
  channel: title === null ? null : "Linea E2E",
  durationMs,
  thumbnailUrl: null,
  unplayable: null,
  from: "innertube",
  ...over,
});

const YT_QUEUE: QueueItem[] = [
  YT_ITEM("lineaplay01", "Red Bottoms", 18_000, { thumbnailUrl: THUMB_RED }),
  YT_ITEM("lineaplay02", "Linea player two", 20_000, { thumbnailUrl: THUMB_TEAL }),
  YT_ITEM("lineaadvid1", "Linea player ad", 30_000, { thumbnailUrl: THUMB_GOLD }),
];

/** A busca do YouTube Music: músicas (capa quadrada) e vídeos (16:9), na ordem dele. */
const YT_RESULTS: SearchResult[] = [
  { videoId: "lineasong01", title: "Linea song one", channel: "Linea E2E", durationMs: 20_000, thumbnailUrl: ART_PINK, kind: "song" },
  { videoId: "lineaplay01", title: "Linea player one", channel: "Linea E2E", durationMs: 20_000, thumbnailUrl: THUMB_RED, kind: "video" },
  { videoId: "lineasong02", title: "Linea song two", channel: "Linea E2E", durationMs: 20_000, thumbnailUrl: ART_GREEN, kind: "song" },
  { videoId: "lineaplay02", title: "Linea player two", channel: "Linea E2E", durationMs: 20_000, thumbnailUrl: THUMB_TEAL, kind: "video" },
  { videoId: "lineablock1", title: "Linea player blocked", channel: "Linea E2E", durationMs: 20_000, thumbnailUrl: THUMB_GOLD, kind: "video" },
  { videoId: "lineaadvid1", title: "Linea player ad, a title long enough to wrap in a narrow panel", channel: "Linea E2E", durationMs: 30_000, thumbnailUrl: THUMB_BLUE, kind: "video" },
];

const YT_PLAYING: YouTubeFixture = { tab: "lyrics", queue: YT_QUEUE, current: 0, status: { status: "playing" } };

const YT_SEARCH: YouTubeFixture = { ...YT_PLAYING, tab: "search", query: "linea player", results: YT_RESULTS };

const YT_QUEUE_BLOCKED: YouTubeFixture = {
  ...YT_PLAYING,
  tab: "queue",
  current: 2,
  queue: [
    YT_ITEM("lineaplay01", "Linea player one", 20_000, { thumbnailUrl: THUMB_TEAL }),
    YT_ITEM("lineablock1", "Linea player blocked", 20_000, { unplayable: "embed-blocked", thumbnailUrl: THUMB_GOLD }),
    YT_ITEM("lineaplay02", "Linea player two", 20_000, { thumbnailUrl: THUMB_RED }),
    YT_ITEM("dQw4w9WgXcQ", null, null, { from: "player" }),
  ],
};

const BASE: Omit<PfbFixture, "name" | "cover"> = {
  title: "Red Bottoms",
  artist: "ADÉLA",
  isPlaying: true,
  positionMs: 6200,
  durationMs: 18000,
  lines: PFB_LINES,
  currentLineId: "l3",
};

export const PFB_FIXTURES: Record<string, PfbFixture> = {
  "playing1col-dark": { ...BASE, name: "playing1col-dark", cover: DARK_COVER, coverIsImage: true },
  "playing1col-bright": {
    ...BASE,
    name: "playing1col-bright",
    cover: BRIGHT_COVER,
    coverIsImage: true,
  },
  /** O mesmo fixture no tamanho REAL de uso (preset `oneColumn`, 380×600). */
  "playing1col-tall-dark": {
    ...BASE,
    name: "playing1col-tall-dark",
    cover: DARK_COVER,
    coverIsImage: true,
  },
  /** 2 colunas, contra `playing2col-dark.png` (820×560). */
  "playing2col-dark": {
    ...BASE,
    name: "playing2col-dark",
    cover: DARK_COVER,
    coverIsImage: true,
    surface: "twoColumn",
  },
  "playing2col-bright": {
    ...BASE,
    name: "playing2col-bright",
    cover: BRIGHT_COVER,
    coverIsImage: true,
    surface: "twoColumn",
  },
  /**
   * O MESMO 2 colunas, com a capa como IMAGEM em vez de degradê de CSS.
   *
   * Existe por uma limitação do rig, não do produto: a extração de cor da capa
   * amostra um `<img>` por canvas, e uma capa que é `background-image` de CSS
   * não tem pixel para amostrar — nos outros fixtures o vidro cai no fallback
   * `#12141c` e a coluna sai preta onde o nativo sai roxa. Aqui ela é uma
   * imagem de verdade, e o vidro tingido é exercido de ponta a ponta.
   */
  "playing2col-tinted": {
    ...BASE,
    name: "playing2col-tinted",
    cover: FIXTURE_THUMB,
    coverIsImage: true,
    surface: "twoColumn",
  },
  /** O dock, contra `playing-dock.png` (420×56). */
  "playing-dock": { ...BASE, name: "playing-dock", cover: DARK_COVER, surface: "dock" },
  /** Procurando a letra, contra `playing1col-resolving.png` (380×600). */
  "playing1col-tall-resolving": {
    ...BASE,
    name: "playing1col-tall-resolving",
    cover: DARK_COVER,
    lines: [],
    lyricsPhase: "resolving",
  },
  /** Sem letra por travamento, contra `playing1col-none-stalled.png`. */
  "playing1col-tall-none-stalled": {
    ...BASE,
    name: "playing1col-tall-none-stalled",
    cover: DARK_COVER,
    lines: [],
    lyricsPhase: "none",
    noLyricsCause: "stalled",
  },
  /** As bolinhas do interlúdio, contra `playing1col-instrumental.png`. */
  "playing1col-tall-instrumental": {
    ...BASE,
    name: "playing1col-tall-instrumental",
    cover: DARK_COVER,
    lines: INSTRUMENTAL_LINES,
    currentLineId: INSTRUMENTAL_CURRENT_ID,
    positionMs: 6_000,
    durationMs: 30_000,
  },
  /** Karaokê por palavra. Sem gêmeo no rig — ver `WORD_LINES`. */
  "playing1col-tall-words": {
    ...BASE,
    name: "playing1col-tall-words",
    cover: DARK_COVER,
    lines: WORD_LINES,
    positionMs: 7_500,
  },
  /** O recado de falha de comando. Ver `commandError`. */
  "playing1col-tall-erro": {
    ...BASE,
    name: "playing1col-tall-erro",
    cover: DARK_COVER,
    commandError: "Não deu para fazer isso. Tente de novo.",
  },
  /** A superfície `youtube` larga: letra ao lado do vídeo (1100×600). */
  "youtube-beside-lyrics": { ...BASE, name: "youtube-beside-lyrics", cover: DARK_COVER, surface: "youtube", youtube: YT_PLAYING },
  /** A superfície `youtube` alta: letra embaixo do vídeo (520×700). */
  "youtube-below-lyrics": { ...BASE, name: "youtube-below-lyrics", cover: DARK_COVER, surface: "youtube", youtube: YT_PLAYING },
  /** A busca com resultados (cartões com miniatura de 128×72), larga e alta. */
  "youtube-beside-search": { ...BASE, name: "youtube-beside-search", cover: DARK_COVER, surface: "youtube", youtube: YT_SEARCH },
  "youtube-below-search": { ...BASE, name: "youtube-below-search", cover: DARK_COVER, surface: "youtube", youtube: YT_SEARCH },
  /** A fila com um item bloqueado e um item sem título (o que o player ainda não preencheu), larga e alta. */
  "youtube-beside-queue": { ...BASE, name: "youtube-beside-queue", cover: DARK_COVER, surface: "youtube", youtube: YT_QUEUE_BLOCKED },
  "youtube-below-queue": { ...BASE, name: "youtube-below-queue", cover: DARK_COVER, surface: "youtube", youtube: YT_QUEUE_BLOCKED },
  /** Letra sem tempo: todas as linhas, nenhuma destacada. */
  "youtube-lyrics-unsynced": { ...BASE, name: "youtube-lyrics-unsynced", cover: DARK_COVER, surface: "youtube", synced: false, youtube: YT_PLAYING },
  /** Letra sem tempo enquanto a sincronia pelo áudio prepara o modelo: o selo de vidro diz o passo. */
  "youtube-lyrics-syncing": {
    ...BASE,
    name: "youtube-lyrics-syncing",
    cover: DARK_COVER,
    surface: "youtube",
    synced: false,
    sync: { status: "preparing", percent: 42 },
    youtube: YT_PLAYING,
  },
  /** A busca da barra na janela comum: no retângulo da letra, embaixo da barra (uma coluna). */
  "playing1col-tall-search": {
    ...BASE,
    name: "playing1col-tall-search",
    cover: FIXTURE_THUMB,
    coverIsImage: true,
    regular: { query: "linea player", results: YT_RESULTS },
  },
  /** A busca sobre a tela sem nada tocando: no lugar do texto dela, que não é desenhado embaixo. */
  "idle-search": {
    ...BASE,
    name: "idle-search",
    cover: FIXTURE_THUMB,
    surface: "idle",
    regular: { query: "linea player", results: YT_RESULTS },
  },
  /** A mesma busca em duas colunas: dona da coluna de vidro, a capa 28% mais escura. */
  "playing2col-search": {
    ...BASE,
    name: "playing2col-search",
    cover: FIXTURE_THUMB,
    coverIsImage: true,
    surface: "twoColumn",
    regular: { query: "linea player", results: YT_RESULTS },
  },
  /** O mesmo selo na janela comum (uma coluna e duas), ouvindo a música. */
  "playing1col-tall-syncing": {
    ...BASE,
    name: "playing1col-tall-syncing",
    cover: FIXTURE_THUMB,
    coverIsImage: true,
    synced: false,
    sync: { status: "transcribing" },
  },
  "playing2col-syncing": {
    ...BASE,
    name: "playing2col-syncing",
    cover: FIXTURE_THUMB,
    coverIsImage: true,
    surface: "twoColumn",
    synced: false,
    sync: { status: "downloading-audio" },
  },
};
