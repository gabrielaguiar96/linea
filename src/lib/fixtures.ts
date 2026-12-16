// Origem: lyric-overlay-plus 346c2e17:src/lib/fixtures.ts (sem as fixtures de fila e busca)
/**
 * As fixtures da galeria (`scripts/snapshots.ts`): cada tela, com capas e letra de teste, sem rede.
 * `fixtureFor(nome, tom)` veste a fixture com a capa do tom (`dark` ou `light`).
 *
 * Só dev: entra por `?fixture=<nome>&tone=<tom>` na URL da janela.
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

/**
 * As linhas de teste são o texto dos desenhos aprovados (`docs/specs/assets/2026-12-16-redesenho/lote1.png`),
 * de uma música de Josh Woodward (CC BY 4.0, `tests/fixtures/covers/ATTRIBUTION.md`): texto de teste.
 */
export const PFB_LINES: FixtureLine[] = [
  { id: "l1", text: "Gravity pulls it to earth", timestampMs: 0 },
  { id: "l2", text: "Everyone to a season", timestampMs: 3000 },
  { id: "l3", text: "Everything falls into place", timestampMs: 6000 },
  { id: "l4", text: "Witness the fall of Grace", timestampMs: 9000 },
  { id: "l5", text: "Grace, none of us blamed you", timestampMs: 12000 },
];

/**
 * As capas do rig são imagens de verdade (JPEG, CC BY 4.0), servidas pela galeria em `/fixture-covers/`
 * a partir de `tests/fixtures/covers/`: a tinta, a lente e o vidro só acendem com pixel para amostrar.
 * `dark` e `light` são as capas dos dois tons; as outras quatro vestem as miniaturas das listas.
 */
export const COVERS = {
  dark: "/fixture-covers/dirty-wings.jpg",
  light: "/fixture-covers/the-beautiful-machine.jpg",
  ashes: "/fixture-covers/ashes.jpg",
  perAspera: "/fixture-covers/per-aspera.jpg",
  addressedToTheStars: "/fixture-covers/addressed-to-the-stars.jpg",
  standardDeviations: "/fixture-covers/standard-deviations.jpg",
} as const;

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
    text: "Everything falls into place",
    timestampMs: 6_000,
    words: [
      { text: "Everything", startMs: 6_000, endMs: 6_900 },
      { text: "falls", startMs: 6_900, endMs: 7_500 },
      { text: "into", startMs: 7_500, endMs: 8_100 },
      { text: "place", startMs: 8_100, endMs: 9_000 },
    ],
  },
  PFB_LINES[3],
  PFB_LINES[4],
];

export type PfbFixture = {
  name: string;
  /** `null`: a faixa sem capa (a `playing-nocover`). */
  cover: string | null;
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
};

export type YouTubeFixture = {
  tab: "lyrics" | "queue" | "search";
  queue: QueueItem[];
  current: number | null;
  status: PlayerStatus;
  query?: string;
  results?: SearchResult[];
};

/** Itens de teste: músicas de Josh Woodward (os ids de 11 caracteres são os do catálogo do e2e). */
const YT_ITEM = (videoId: string, title: string | null, durationMs: number | null, over: Partial<QueueItem> = {}): QueueItem => ({
  videoId,
  title,
  channel: title === null ? null : "Josh Woodward",
  durationMs,
  thumbnailUrl: null,
  unplayable: null,
  from: "innertube",
  ...over,
});

const YT_QUEUE: QueueItem[] = [
  YT_ITEM("lineaplay01", "Gravity", 18_000, { thumbnailUrl: COVERS.dark }),
  YT_ITEM("lineaplay02", "Let It In", 20_000, { thumbnailUrl: COVERS.ashes }),
  YT_ITEM("lineaadvid1", "Space Camp", 30_000, { thumbnailUrl: COVERS.perAspera }),
];

/** A busca do YouTube Music: músicas e vídeos, na ordem dele. */
const YT_RESULTS: SearchResult[] = [
  { videoId: "lineasong01", title: "Saboteurs", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.standardDeviations, kind: "song" },
  { videoId: "lineaplay01", title: "Gravity", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.dark, kind: "video" },
  { videoId: "lineasong02", title: "Let It In", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.ashes, kind: "song" },
  { videoId: "lineaplay02", title: "Space Camp", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.perAspera, kind: "video" },
  { videoId: "lineablock1", title: "The Key", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.addressedToTheStars, kind: "video" },
  { videoId: "lineaadvid1", title: "Saboteurs (Live), a title long enough to wrap in a narrow panel", channel: "Josh Woodward", durationMs: 30_000, thumbnailUrl: COVERS.light, kind: "video" },
];

const YT_PLAYING: YouTubeFixture = { tab: "lyrics", queue: YT_QUEUE, current: 0, status: { status: "playing" } };

const YT_SEARCH: YouTubeFixture = { ...YT_PLAYING, tab: "search", query: "josh woodward", results: YT_RESULTS };

const YT_QUEUE_BLOCKED: YouTubeFixture = {
  ...YT_PLAYING,
  tab: "queue",
  current: 2,
  queue: [
    YT_ITEM("lineaplay01", "Saboteurs", 20_000, { thumbnailUrl: COVERS.standardDeviations }),
    YT_ITEM("lineablock1", "The Key", 20_000, { unplayable: "embed-blocked", thumbnailUrl: COVERS.addressedToTheStars }),
    YT_ITEM("lineaplay02", "Gravity", 20_000, { thumbnailUrl: COVERS.dark }),
    YT_ITEM("dQw4w9WgXcQ", null, null, { from: "player" }),
  ],
};

const BASE: Omit<PfbFixture, "name" | "cover"> = {
  title: "Gravity",
  artist: "Josh Woodward",
  isPlaying: true,
  positionMs: 6200,
  durationMs: 18000,
  lines: PFB_LINES,
  currentLineId: "l3",
};

export const PFB_FIXTURES: Record<string, PfbFixture> = {
  /** O mesmo fixture no tamanho REAL de uso (preset `oneColumn`, 380×600). */
  "playing1col-tall": {
    ...BASE,
    name: "playing1col-tall",
    cover: COVERS.dark,
    coverIsImage: true,
  },
  /** 2 colunas, contra `playing2col-dark.png` (820×560). */
  "playing2col-dark": {
    ...BASE,
    name: "playing2col-dark",
    cover: COVERS.dark,
    coverIsImage: true,
    surface: "twoColumn",
  },
  /** O dock, contra `playing-dock.png` (420×56). */
  "playing-dock": { ...BASE, name: "playing-dock", cover: COVERS.dark, surface: "dock" },
  /** Procurando a letra, contra `playing1col-resolving.png` (380×600). */
  "playing1col-tall-resolving": {
    ...BASE,
    name: "playing1col-tall-resolving",
    cover: COVERS.dark,
    lines: [],
    lyricsPhase: "resolving",
  },
  /** Sem letra por travamento, contra `playing1col-none-stalled.png`. */
  "playing1col-tall-none-stalled": {
    ...BASE,
    name: "playing1col-tall-none-stalled",
    cover: COVERS.dark,
    lines: [],
    lyricsPhase: "none",
    noLyricsCause: "stalled",
  },
  /** As bolinhas do interlúdio, contra `playing1col-instrumental.png`. */
  "playing1col-tall-instrumental": {
    ...BASE,
    name: "playing1col-tall-instrumental",
    cover: COVERS.dark,
    lines: INSTRUMENTAL_LINES,
    currentLineId: INSTRUMENTAL_CURRENT_ID,
    positionMs: 6_000,
    durationMs: 30_000,
  },
  /** Karaokê por palavra. Sem gêmeo no rig — ver `WORD_LINES`. */
  "playing1col-tall-words": {
    ...BASE,
    name: "playing1col-tall-words",
    cover: COVERS.dark,
    lines: WORD_LINES,
    positionMs: 7_500,
  },
  /** A superfície `youtube` larga: letra ao lado do vídeo (1100×600). */
  "youtube-beside-lyrics": { ...BASE, name: "youtube-beside-lyrics", cover: COVERS.dark, surface: "youtube", youtube: YT_PLAYING },
  /** A superfície `youtube` alta: letra embaixo do vídeo (520×700). */
  "youtube-below-lyrics": { ...BASE, name: "youtube-below-lyrics", cover: COVERS.dark, surface: "youtube", youtube: YT_PLAYING },
  /** A busca com resultados (cartões com miniatura de 128×72), larga e alta. */
  "youtube-beside-search": { ...BASE, name: "youtube-beside-search", cover: COVERS.dark, surface: "youtube", youtube: YT_SEARCH },
  "youtube-below-search": { ...BASE, name: "youtube-below-search", cover: COVERS.dark, surface: "youtube", youtube: YT_SEARCH },
  /** A fila com um item bloqueado e um item sem título (o que o player ainda não preencheu), larga e alta. */
  "youtube-beside-queue": { ...BASE, name: "youtube-beside-queue", cover: COVERS.dark, surface: "youtube", youtube: YT_QUEUE_BLOCKED },
  "youtube-below-queue": { ...BASE, name: "youtube-below-queue", cover: COVERS.dark, surface: "youtube", youtube: YT_QUEUE_BLOCKED },
  /** Letra sem tempo: todas as linhas, nenhuma destacada. */
  "youtube-lyrics-unsynced": { ...BASE, name: "youtube-lyrics-unsynced", cover: COVERS.dark, surface: "youtube", synced: false, youtube: YT_PLAYING },
  /** Letra sem tempo enquanto a sincronia pelo áudio prepara o modelo: o selo de vidro diz o passo. */
  "youtube-lyrics-syncing": {
    ...BASE,
    name: "youtube-lyrics-syncing",
    cover: COVERS.dark,
    surface: "youtube",
    synced: false,
    sync: { status: "preparing", percent: 42 },
    youtube: YT_PLAYING,
  },
  /** A busca da barra na janela comum: no retângulo da letra, embaixo da barra (uma coluna). */
  "playing1col-tall-search": {
    ...BASE,
    name: "playing1col-tall-search",
    cover: COVERS.dark,
    coverIsImage: true,
    regular: { query: "josh woodward", results: YT_RESULTS },
  },
  /** A busca sobre a tela sem nada tocando: no lugar do texto dela, que não é desenhado embaixo. */
  "idle-search": {
    ...BASE,
    name: "idle-search",
    cover: COVERS.dark,
    surface: "idle",
    regular: { query: "josh woodward", results: YT_RESULTS },
  },
  /** A mesma busca em duas colunas: dona da coluna de vidro, a capa 28% mais escura. */
  "playing2col-search": {
    ...BASE,
    name: "playing2col-search",
    cover: COVERS.dark,
    coverIsImage: true,
    surface: "twoColumn",
    regular: { query: "josh woodward", results: YT_RESULTS },
  },
  /** O mesmo selo na janela comum (uma coluna e duas), ouvindo a música. */
  "playing1col-tall-syncing": {
    ...BASE,
    name: "playing1col-tall-syncing",
    cover: COVERS.dark,
    coverIsImage: true,
    synced: false,
    sync: { status: "transcribing" },
  },
  "playing2col-syncing": {
    ...BASE,
    name: "playing2col-syncing",
    cover: COVERS.dark,
    coverIsImage: true,
    surface: "twoColumn",
    synced: false,
    sync: { status: "downloading-audio" },
  },
};

export type Tone = "dark" | "light";

/** A fixture `name` vestida com a capa do `tone` (a do item atual do YouTube também); `null` se não existe. */
export function fixtureFor(name: string, tone: Tone): PfbFixture | null {
  const base = PFB_FIXTURES[name];
  if (!base) return null;
  if (base.cover === null) return base;
  const out: PfbFixture = { ...base, cover: COVERS[tone] };
  if (base.youtube && base.youtube.current !== null) {
    const current = base.youtube.current;
    out.youtube = {
      ...base.youtube,
      queue: base.youtube.queue.map((item, i) => (i === current ? { ...item, thumbnailUrl: COVERS[tone] } : item)),
    };
  }
  return out;
}
