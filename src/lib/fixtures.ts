// Origem: lyric-overlay-plus 346c2e17:src/lib/fixtures.ts (sem as fixtures de fila e busca)
/**
 * As fixtures da galeria (`scripts/snapshots.ts`): cada tela, com capas e letra de teste, sem rede.
 * `fixtureFor(nome, tom)` veste a fixture com a capa do tom (`dark`, `light` ou `white`, a quase branca gerada).
 *
 * Só dev: entra por `?fixture=<nome>&tone=<tom>` na URL da janela.
 */

import type { Account, AppMenu, HomeItem, HomeState, SheetOf, SignIn, UpdateNotice } from "../home/home";
import { demoView, type Offer, songFrom, songLines } from "../onboarding/onboarding";
import type { Radio } from "../player/queue";
import type { SearchView } from "../player/search";
import { instrumentalDisplayLines } from "./instrumental";
import type { PlayerStatus, QueueItem, SearchResult, SyncStatus, WireVolume } from "./state";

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
 * A letra que continua depois de `PFB_LINES`, como nos desenhos do lado a lado e do modo YouTube
 * (`lote3-youtube.png`, `lote3-outras-telas.png`): a música segue, e a letra vai até o fim do painel.
 */
export const SONG_LINES: FixtureLine[] = [
  ...PFB_LINES,
  { id: "l6", text: "Gravity pulls it to earth", timestampMs: 13_500 },
  { id: "l7", text: "Everyone to a season", timestampMs: 14_500 },
  { id: "l8", text: "Everything falls into place", timestampMs: 15_500 },
  { id: "l9", text: "Witness the fall of Grace", timestampMs: 16_500 },
];

/** No meio da música: a atual é a décima linha, com nove antes dela e oito depois. */
const DEEP_LINES: FixtureLine[] = [0, 1].flatMap((verse) => SONG_LINES.map((line, i) => ({ ...line, id: `d${verse * SONG_LINES.length + i + 1}`, timestampMs: (verse * SONG_LINES.length + i) * 1000 })));
const DEEP = { lines: DEEP_LINES, currentLineId: "d10", positionMs: 9_200, durationMs: 18_000 };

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
  /** A generated near-white square (245, 244, 240): the veil's hardest cover, with no credit to give. */
  white: "/fixture-covers/near-white.jpg",
  /**
   * A generated 16:9 video thumbnail (854 x 480, hq720's shape, no bars): dark, with two white areas a fifth
   * of its width wide, behind the panel's top beside the video and behind the info strip, the panel's
   * section titles below it. A bright spot the blur does not melt: the YouTube backdrop's floors measured on
   * a thumbnail's own shape (`blurInCells`).
   */
  thumbnail: "/fixture-covers/thumbnail-16x9.jpg",
} as const;

/**
 * O instrumental como o desenho (lote 2, quadro "instrumental"): "Everything falls into place", as bolinhas
 * e "Witness the fall of Grace", e nada depois. Um vão só: a duração acaba antes de a última linha deixar
 * sobra para um outro (`instrumentalDisplayLines`), que desenharia uma segunda fileira que o desenho não
 * tem. O outro continua testado em `instrumental.test.ts`.
 */
export const INSTRUMENTAL_LINES: FixtureLine[] = [
  { id: "a", text: "Everything falls into place", timestampMs: 0 },
  { id: "b", text: "Witness the fall of Grace", timestampMs: 20_000 },
];
export const INSTRUMENTAL_DURATION_MS = 30_000;

/**
 * A fileira do vão, como `instrumentalDisplayLines` a fabrica. O id é GERADO (`__instr__break-<i>-<startMs>`),
 * então tem de sair da mesma função — escrevê-lo à mão é o tipo de constante que envelhece calada e deixa o
 * fixture destacando a linha errada.
 */
const INSTRUMENTAL_ROW = instrumentalDisplayLines(INSTRUMENTAL_LINES, {
  synced: true,
  approximateTiming: false,
  durationMs: INSTRUMENTAL_DURATION_MS,
}).find((line) => line.isInstrumental);
const INSTRUMENTAL_CURRENT_ID = INSTRUMENTAL_ROW?.id ?? "a";
/** O relógio a 70% do vão: duas bolinhas cheias e a terceira ainda vazia, como desenhadas. */
export const INSTRUMENTAL_POSITION_MS = Math.round(
  (INSTRUMENTAL_ROW?.timestampMs ?? 0) + 0.7 * (INSTRUMENTAL_LINES[1].timestampMs - (INSTRUMENTAL_ROW?.timestampMs ?? 0)),
);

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

/** A linha auxiliar: duas sob cada uma das três linhas do meio (texto de teste, como a letra). */
const AUX_LINES: Record<string, string[]> = {
  l2: ["Cada um tem a sua estação", "Cada uno tiene su estación"],
  l3: ["Tudo se encaixa", "Todo encaja en su lugar"],
  l4: ["Testemunhe a queda da Graça", "Testigo de la caída de Gracia"],
};

/** Uma linha de 120 caracteres sem espaço: tem de quebrar (`overflow-wrap: anywhere`), nunca vazar. */
const LONG_WORD = "Everythingfallsintoplace".repeat(6);

const LONG_LINES: FixtureLine[] = [PFB_LINES[0], PFB_LINES[1], { ...PFB_LINES[2], text: LONG_WORD }, PFB_LINES[3], PFB_LINES[4]];

/** A linha atual de 60 caracteres, que quebra em três fileiras a 30 px na coluna de 380. */
const THREE_ROW_LINES: FixtureLine[] = [PFB_LINES[0], PFB_LINES[1], { ...PFB_LINES[2], text: "Everything falls into place when the whole choir sings along" }, PFB_LINES[3], PFB_LINES[4]];

/** Todas as linhas em duas ou três fileiras a 40 px, o maior corpo: numa janela quadrada a seguinte não cabe inteira. */
const SQUARE_LINES: FixtureLine[] = [
  PFB_LINES[0],
  { ...PFB_LINES[1], text: "Everyone is coming home before the winter" },
  { ...PFB_LINES[2], text: "Everything falls into place when the whole choir sings" },
  { ...PFB_LINES[3], text: "Nobody in the room remembers how the season began before" },
  PFB_LINES[4],
];

/** A linha atual que quebra em quatro fileiras a 22 px na janela mínima do modo YouTube (480 px): 104 px, a área toda da letra. */
const FOUR_ROW_LINES: FixtureLine[] = [
  PFB_LINES[0],
  PFB_LINES[1],
  { ...PFB_LINES[2], text: "Everything falls into place when the whole choir sings along and nobody in the room remembers the winter before it all began" },
  PFB_LINES[3],
  PFB_LINES[4],
];

/**
 * A linha de cima da atual em duas e três fileiras no painel ao lado do vídeo (a 960 × 600 e a 810 × 536 da
 * captura do Mac do CI), como a galeria as mede nos dois tamanhos: "Everyone to a" / "season, every heart" /
 * "to a home".
 */
const ABOVE_TWO: FixtureLine[] = [PFB_LINES[0], { ...PFB_LINES[1], text: "Everyone to a season, every heart" }, ...SONG_LINES.slice(2)];
const ABOVE_THREE: FixtureLine[] = [
  PFB_LINES[0],
  { ...PFB_LINES[1], text: "Everyone to a season, every heart to a home and back again" },
  ...SONG_LINES.slice(2),
];

/** O começo da música: a primeira linha é a atual, nada acima dela. */
const FIRST: Pick<PfbFixture, "currentLineId" | "positionMs"> = { currentLineId: "l1", positionMs: 1_000 };
/** O começo com a primeira linha em quatro fileiras na coluna: alta demais para o lugar da linha de cima. */
const FIRST_LONG_LINES: FixtureLine[] = [{ ...PFB_LINES[0], text: "Gravity pulls it to earth, every leaf and every stone and every one of us" }, ...SONG_LINES.slice(1)];
/** O começo ao lado do vídeo a 960 × 600: uma primeira linha que cabe numa fileira no painel de 346 px. */
const FIRST_SHORT_LINES: FixtureLine[] = [{ ...PFB_LINES[0], text: "Gravity pulls us in" }, ...SONG_LINES.slice(1)];
/** A primeira linha com as duas linhas auxiliares, e a segunda com as dela. */
const FIRST_AUX: Record<string, string[]> = { l1: ["A gravidade o puxa para a terra", "La gravedad lo atrae a la tierra"], l2: AUX_LINES.l2 };
/** A introdução instrumental: a primeira linha só aos 10 s, e as bolinhas na vez dela antes disso. */
const INTRO_LINES: FixtureLine[] = PFB_LINES.map((line) => ({ ...line, timestampMs: (line.timestampMs ?? 0) + 10_000 }));
const INTRO_DURATION_MS = 28_000;
const INTRO_ROW_ID =
  instrumentalDisplayLines(INTRO_LINES, { synced: true, approximateTiming: false, durationMs: INTRO_DURATION_MS }).find((line) => line.isInstrumental)?.id ?? "l1";

/** A barra com a linha atual e a próxima de mais de 100 caracteres, com espaços: nenhuma cabe em 420 px e as duas reticenciam. */
const DOCK_LONG_LINES: FixtureLine[] = [
  PFB_LINES[0],
  PFB_LINES[1],
  { ...PFB_LINES[2], text: "Everything falls into place when the whole choir sings the last verse of the old song at the end of the night" },
  { ...PFB_LINES[3], text: "Witness the fall of Grace as the lanterns go out one by one along the quiet river and the town falls asleep" },
  PFB_LINES[4],
];

/** O verso atual em palavras, longo demais para a barra: as cantadas vão além da primeira fileira. */
const DOCK_LONG_WORDS: FixtureLine[] = [
  PFB_LINES[0],
  PFB_LINES[1],
  {
    id: "l3",
    text: "Everything falls into place when the choir sings",
    timestampMs: 6_000,
    words: ["Everything", "falls", "into", "place", "when", "the", "choir", "sings"].map((text, i) => ({ text, startMs: 6_000 + i * 200, endMs: 6_200 + i * 200 })),
  },
  PFB_LINES[3],
  PFB_LINES[4],
];

/** A letra em hebraico (a tradução das linhas de teste): da direita para a esquerda. */
const RTL_LINES: FixtureLine[] = [
  { id: "l1", text: "הכובד מושך אותו אל האדמה", timestampMs: 0 },
  { id: "l2", text: "לכל אחד יש עונה", timestampMs: 3000 },
  { id: "l3", text: "הכול נופל למקומו", timestampMs: 6000 },
  { id: "l4", text: "עדים לנפילת החסד", timestampMs: 9000 },
  { id: "l5", text: "חסד, אף אחד מאיתנו לא האשים אותך", timestampMs: 12000 },
];

/** Letras ligadas: onde uma encosta na outra, os dois traços se sobrepõem. A atual tem o tempo de cada palavra. */
const ARABIC_LINES: FixtureLine[] = [
  { id: "l1", text: "الليل طويل والنجوم بعيدة", timestampMs: 0 },
  { id: "l2", text: "أمشي وحيدا نحو البحر", timestampMs: 3000 },
  {
    id: "l3",
    text: "كل شيء يعود إلى مكانه",
    timestampMs: 6000,
    words: [
      { text: "كل", startMs: 6_000, endMs: 6_600 },
      { text: "شيء", startMs: 6_600, endMs: 7_200 },
      { text: "يعود", startMs: 7_200, endMs: 7_800 },
      { text: "إلى", startMs: 7_800, endMs: 8_400 },
      { text: "مكانه", startMs: 8_400, endMs: 9_000 },
    ],
  },
  { id: "l4", text: "نحن شهود على الضوء", timestampMs: 9000 },
  { id: "l5", text: "يا قلبي لا تخف من الريح", timestampMs: 12000 },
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
  /** `false`: nothing is playing (the locked bar's "Nada tocando"); the default is a track. */
  hasTrack?: boolean;
  /**
   * Qual SUPERFÍCIE o fixture desenha. A janela do rig manda o tamanho, mas
   * quem escolhe o componente é o App — e no fixture não há `resize` para
   * derivar dele com confiança.
   */
  surface?: "oneColumn" | "twoColumn" | "dock" | "youtube" | "idle" | "home" | "attached";
  /** O Início, sem rede. */
  home?: HomeState & { search?: Partial<SearchView>; failed?: HomeItem; update?: UpdateNotice };
  /** A primeira abertura: a marca, parada no instante `ink`, ou "Seus players" no lugar da letra. */
  onboarding?: { ink?: number; places?: boolean; offer?: Offer; account?: Account };
  /** O menu do Início, aberto, num desktop sem bandeja. */
  menu?: AppMenu;
  /** A folha do login sobre o Início. */
  signIn?: SignIn;
  /** Para que ela é: entrar (o padrão), ou a pergunta de consentimento do YouTube. */
  sheetOf?: SheetOf;
  /** A letra tem tempo (padrão `true`); sem tempo, nenhuma linha fica destacada. */
  synced?: boolean;
  /** A sincronia pelo áudio em curso (o selo "Sincronizando", com o passo no rótulo); sem ela, nenhuma. */
  sync?: SyncStatus;
  /** A superfície `youtube`: a fila, a aba aberta e a busca, sem rede (a imagem do item faz as vezes do vídeo). */
  youtube?: YouTubeFixture;
  /** A barra da janela comum com a busca aberta (e os resultados dados, sem rede); pode começar buscando ou com erro. */
  regular?: {
    query?: string;
    results?: SearchResult[];
    searching?: boolean;
    error?: "network" | "changed";
    /** The panel the regular window opens on (the search when `query` is given). */
    panel?: "search" | "queue" | "lyrics";
    /** Linea's queue, for the regular window's ≡ (its player is closed, so not `youtube`). */
    queue?: { items: QueueItem[]; current: number | null; radio?: Partial<Radio> };
  };
  /** A capa é uma IMAGEM (`data:`), não um `background-image` de CSS. */
  coverIsImage?: boolean;
  /** As linhas auxiliares (romanização e tradução, plano 6) por id de linha. */
  aux?: Record<string, string[]>;
  /** O idioma da letra, quando se sabe. */
  language?: string;
  /** The line that leads to the browser's extension. */
  invited?: boolean;
  /** A casa na barra de cima, como no app: sem ela a barra tem um botão a menos. */
  withHome?: boolean;
  /** Estados da letra, para os snapshots `playing1col-resolving` e afins. */
  lyricsPhase?: "idle" | "resolving" | "found" | "none";
  noLyricsCause?: "track" | "stalled";
  /** "Tentar de novo" em curso (no app, do toque até a resposta do núcleo): a galeria o liga direto. */
  retrying?: boolean;
  /** O volume de quem toca (padrão 62, o do desenho); `"unasked"`: ninguém sabe ainda; `null`: não há volume que mude. */
  volume?: WireVolume | null;
};

export type YouTubeFixture = {
  tab: "lyrics" | "queue" | "search";
  queue: QueueItem[];
  current: number | null;
  status: PlayerStatus;
  /** "Reprodução automática": quantas do fim são dela, e como vai a busca; sem isto, ligada e ainda sem nada. */
  radio?: Partial<Radio>;
  query?: string;
  results?: SearchResult[];
  /** A busca começa buscando (o indicador), ou com o erro do comando. */
  searching?: boolean;
  error?: "network" | "changed";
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

/** A cover as YouTube Music names a song's square art (`pictureKind`). */
const songArt = (cover: string) => `${cover}#=w544-h544-l90-rj`;

/** A clip and two songs, so a list shows both shapes of picture. */
const YT_QUEUE: QueueItem[] = [
  YT_ITEM("lineaplay01", "Gravity", 18_000, { thumbnailUrl: COVERS.dark, pair: { videoId: "lineasong01", kind: "song" } }),
  YT_ITEM("lineaplay02", "Let It In", 20_000, { thumbnailUrl: songArt(COVERS.ashes) }),
  YT_ITEM("lineaadvid1", "Space Camp", 30_000, { thumbnailUrl: songArt(COVERS.perAspera) }),
];

/** A busca do YouTube Music: músicas e vídeos, na ordem dele, sem seções. A lista rola: o que a rolagem esconde não é medido. */
const YT_RESULTS: SearchResult[] = [
  { videoId: "lineasong01", title: "Saboteurs", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.standardDeviations, kind: "song" },
  { videoId: "lineaplay01", title: "Gravity", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.dark, kind: "video" },
  { videoId: "lineasong02", title: "Let It In", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.ashes, kind: "song" },
  { videoId: "lineaadvid1", title: "Saboteurs (Live), a title long enough to wrap in a narrow panel", channel: "Josh Woodward", durationMs: 30_000, thumbnailUrl: COVERS.light, kind: "video" },
  { videoId: "lineaplay02", title: "Space Camp", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.perAspera, kind: "video" },
  { videoId: "lineablock1", title: "The Key", channel: "Josh Woodward", durationMs: 20_000, thumbnailUrl: COVERS.addressedToTheStars, kind: "video" },
];

const YT_PLAYING: YouTubeFixture = { tab: "lyrics", queue: YT_QUEUE, current: 0, status: { status: "playing" } };

const YT_SEARCH: YouTubeFixture = { ...YT_PLAYING, tab: "search", query: "josh woodward", results: YT_RESULTS };
/** Os estados da busca no painel: buscando, nada encontrado e os dois erros do comando. */
const YT_SEARCH_STATES: Record<"searching" | "nothing" | "offline" | "changed", YouTubeFixture> = {
  searching: { ...YT_PLAYING, tab: "search", query: "josh woodward", searching: true },
  nothing: { ...YT_PLAYING, tab: "search", query: "xqzvk", results: [] },
  offline: { ...YT_PLAYING, tab: "search", query: "josh woodward", error: "network" },
  changed: { ...YT_PLAYING, tab: "search", query: "josh woodward", error: "changed" },
};

/** O player carregando o vídeo atual e o player que falhou: o recado na linha de informação, no lugar do canal. */
const YT_LOADING: YouTubeFixture = { ...YT_PLAYING, status: { status: "loading" } };
const YT_FAILED: YouTubeFixture = { ...YT_PLAYING, status: { status: "failed", reason: "ytmusic-offline" } };

/** O item atual que o dono não deixa tocar fora do YouTube: a fila avançou e ele ficou marcado. */
const YT_BLOCKED: YouTubeFixture = {
  ...YT_PLAYING,
  status: { status: "ended" },
  queue: [YT_ITEM("lineablock1", "The Key", 20_000, { unplayable: "embed-blocked", thumbnailUrl: COVERS.addressedToTheStars }), ...YT_QUEUE.slice(1)],
};

/** Título e canal longos no item atual: a linha de informação reticencia antes do transporte. */
const YT_LONG: YouTubeFixture = {
  ...YT_PLAYING,
  queue: [
    YT_ITEM("lineaplay01", "Gravity (Live at the Old Cathedral, Remastered Extended Version with the Full Choir)", 18_000, {
      channel: "Josh Woodward and the Very Long Name of a Band That Never Ends",
      thumbnailUrl: COVERS.dark,
    }),
    ...YT_QUEUE.slice(1),
  ],
};

/**
 * A fila: uma tocada, a atual e três a seguir, com um item que o dono não deixa tocar fora do YouTube e um sem
 * título (o que o player ainda não preencheu). A lista rola e as bordas derretem: o que a rolagem esconde não é medido.
 */
const YT_QUEUE_LIST: YouTubeFixture = {
  ...YT_PLAYING,
  tab: "queue",
  current: 1,
  queue: [
    YT_ITEM("lineaplay02", "Saboteurs", 20_000, { thumbnailUrl: COVERS.standardDeviations }),
    YT_ITEM("lineaplay01", "Gravity", 20_000, { thumbnailUrl: COVERS.dark }),
    YT_ITEM("lineablock1", "The Key", 20_000, { unplayable: "embed-blocked", thumbnailUrl: COVERS.addressedToTheStars }),
    YT_ITEM("lineaplay03", "Let It In", 20_000, { thumbnailUrl: songArt(COVERS.ashes) }),
    YT_ITEM("dQw4w9WgXcQ", null, null, { from: "player" }),
  ],
};

/** A fila com a reprodução automática: uma escolhida depois da atual e, dela, as quatro músicas parecidas do fim. */
const AUTOMATIC_QUEUE: QueueItem[] = [
  YT_ITEM("lineaplay02", "Saboteurs", 20_000, { thumbnailUrl: songArt(COVERS.standardDeviations) }),
  YT_ITEM("lineasong01", "Gravity", 20_000, { thumbnailUrl: songArt(COVERS.dark) }),
  YT_ITEM("lineaplay03", "Let It In", 20_000, { thumbnailUrl: songArt(COVERS.ashes) }),
  YT_ITEM("lineaauto01", "Space Camp", 184_000, { thumbnailUrl: songArt(COVERS.perAspera) }),
  YT_ITEM("lineaauto02", "The Key", 201_000, { thumbnailUrl: songArt(COVERS.addressedToTheStars) }),
  YT_ITEM("lineaauto03", "Orbit", 176_000, { thumbnailUrl: songArt(COVERS.light) }),
  YT_ITEM("lineaauto04", "Ashes", 233_000, { thumbnailUrl: songArt(COVERS.ashes) }),
];
const automaticQueue = (radio: Partial<Radio>) => ({ panel: "queue" as const, queue: { items: AUTOMATIC_QUEUE.slice(0, 3 + (radio.automatic ?? 0)), current: 1, radio } });
/** A música que toca, com o clipe dela: a barra tem "Música | Vídeo". */
const WITH_CLIP = { panel: "lyrics" as const, queue: { items: [YT_ITEM("lineasong01", "Gravity", 20_000, { thumbnailUrl: songArt(COVERS.dark), pair: { videoId: "lineaplay01", kind: "video" } })], current: 0 } };
const WITH_NEXT = { ...WITH_CLIP, queue: { ...WITH_CLIP.queue, items: [...WITH_CLIP.queue.items, YT_ITEM("lineaadvid1", "Space Camp", 252_000, { thumbnailUrl: COVERS.perAspera })] } };

/** Sem letra no modo YouTube (lote3-outras-telas.png): a atual e as três a seguir. */
const YT_NO_LYRICS: YouTubeFixture = {
  ...YT_PLAYING,
  queue: [
    YT_ITEM("lineasong01", "Saboteurs", 214_000, { thumbnailUrl: COVERS.dark }),
    YT_ITEM("lineaadvid1", "Space Camp", 252_000, { thumbnailUrl: COVERS.perAspera }),
    YT_ITEM("lineaplay02", "Let It In", 230_000, { thumbnailUrl: COVERS.ashes }),
    YT_ITEM("lineablock1", "The Key", 245_000, { thumbnailUrl: COVERS.addressedToTheStars }),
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

const VOLUME_LINES: FixtureLine[] = [0, 1, 2, 3].flatMap((verse) =>
  ["Dê o play", "em qualquer player", "e a letra aparece aqui", "Numa coluna só", "numa barra", "do jeito que você quiser", "sempre no tempo da música"].map((text, i) => ({ id: `v${7 * verse + i}`, text, timestampMs: (7 * verse + i) * 8_000 })),
);
const volumeAt = (line: number) => ({ currentLineId: `v${line}`, positionMs: 84_000 });
const VOLUME_BASE: Omit<PfbFixture, "name"> = { ...BASE, cover: COVERS.dark, coverIsImage: true, title: "Primeira música", artist: "Linea", lines: VOLUME_LINES, durationMs: 227_000, regular: WITH_CLIP, withHome: true };

/** Um cartão do Início; `list`: um álbum ou uma playlist. */
const HOME_ITEM = (id: string, title: string, cover: string | null, list?: string): HomeItem => ({
  opens: list === undefined ? { type: "video", videoId: id, kind: "song" } : { type: "collection", id },
  title,
  detail: list ?? "Josh Woodward",
  thumbnailUrl: cover,
});
const HOME_SHELVES: HomeState = {
  signedIn: false,
  fresh: true,
  more: false,
  error: null,
  stillIn: false,
  outdated: false,
  parts: [],
  shelves: [
    {
      title: "Escolhas rápidas",
      items: [
        HOME_ITEM("lineaplay01", "Gravity", COVERS.dark),
        HOME_ITEM("lineasong01", "Saboteurs, um título comprido demais para caber", COVERS.standardDeviations),
        HOME_ITEM("lineaplay02", "Space Camp", COVERS.perAspera),
        HOME_ITEM("lineablock1", "The Key", COVERS.addressedToTheStars),
        HOME_ITEM("lineasong02", "Let It In", COVERS.ashes),
      ],
    },
    {
      title: "Álbuns para você",
      items: [
        HOME_ITEM("OLAK5uy_a", "Ashes", COVERS.ashes, "Álbum • Josh Woodward"),
        HOME_ITEM("OLAK5uy_b", "The Beautiful Machine", COVERS.light, "Álbum • Josh Woodward"),
        HOME_ITEM("PLlinea", "Manhã de sol", null, ""),
        HOME_ITEM("OLAK5uy_c", "Dirty Wings", COVERS.dark, "Álbum • Josh Woodward"),
      ],
    },
  ],
};
/** Prateleiras curtas, que dividem a linha quando cabem. */
const HOME_SHORT: HomeState = {
  ...HOME_SHELVES,
  signedIn: true,
  shelves: [
    { title: "Do seu gosto", items: [HOME_ITEM("RDlinea", "Meu mix", COVERS.addressedToTheStars, "Mix")] },
    { title: "Retrospectivas do ano que passou", items: [HOME_ITEM("PLa", "2026", COVERS.light, ""), HOME_ITEM("PLb", "2025", null, ""), HOME_ITEM("PLc", "2024", COVERS.perAspera, "")] },
    ...HOME_SHELVES.shelves,
  ],
};
/** What an account's Home opens with: its cards have a title alone. */
const HOME_GRID = { title: "Seleção rápida", items: HOME_SHELVES.shelves[0].items.map((item) => ({ ...item, detail: "" })) };
/** Uma prateleira de `título | artistas`, com as capas em roda; `list`: álbuns e playlists. */
const HOME_SHELF = (title: string, list: boolean, cards: string[]) => ({
  title,
  items: cards.map((card, at) => {
    const [name, detail] = card.split(" | ");
    const covers = [COVERS.dark, COVERS.standardDeviations, COVERS.perAspera, COVERS.addressedToTheStars, COVERS.ashes, COVERS.light];
    return { ...HOME_ITEM(`linea-${title}-${at}`, name, covers[(at + title.length) % covers.length], list ? "" : undefined), detail };
  }),
});
/** Um Início cheio. As duas primeiras prateleiras são as que o YouTube Music dá a quem não entrou (lidas em 2026-12-27);
 *  as outras têm o que ele costuma ter: duplas, títulos de duas linhas, uma prateleira curta. */
const HOME_FULL: HomeState = {
  ...HOME_SHELVES,
  shelves: [
    HOME_SHELF("Músicas para churrasco", true, [
      "Resenha Pagode | Ferrugem, Grupo Menos É Mais, Sorriso Maroto, Yan",
      "Brega das antigas | Pablo, Waldik Soriano, Lairton e Seus Teclados, Léo Magalhães",
      "Músicas para churrasco | Marília Mendonça, Grupo Menos É Mais, Simone Mendes, Zé Vaqueiro",
      "Topnejo | Panda, MJ Records, Zé Neto & Cristiano, Gusttavo Lima",
      "Quentura Forró | Wesley Safadão, Zé Vaqueiro, Talita Mel, Léo Foguete",
      "Funk em Alta | MC MENO K, MC Ryan SP, Mc Lele JP, MC Jacaré",
      "Forró das antigas | Noda de Caju, Calcinha Preta, Banda Magníficos, Limão Com Mel",
      "Tremidão | Felipe Amorim, NATTAN, DG e Batidão Stronda, Zé Felipe",
      "Festa do Piseiro | Zé Vaqueiro, NATTAN, Tarcísio do Acordeon, Xand Avião",
      "Sertanejo anos 90 | Continental, Leandro & Leonardo, Chitãozinho & Xororó, Zezé Di Camargo & Luciano",
    ]),
    HOME_SHELF("Mixes de músicas", false, [
      "Resenha 011 (part. DLIMA7, Davi Motta, Iguzin e MC Davi) | DG e Batidão Stronda, Mc Livinho, MC Jvila e Mc Don Juan",
      "Pela Última Vez (Ao Vivo) | Grupo Menos É Mais e NATTAN",
      "Flash (Minha Mente) 💠 | Hugo & Guilherme e Zé Vaqueiro",
      "Sonho de Amor (Ao Vivo) | Natanzinho Lima",
      "Mega Hair (Ao Vivo) | Netto Brito e Luan Pereira",
      "Super Herói (Ao Vivo) | Rey Vaqueiro",
      "BATE COXA | PEDRO SAMPAIO, Mc Iguinho Ct, Gordinho Bolado e MC Marsha",
      "Seu Polícia (Ao Vivo) | Zé Neto & Cristiano",
      "Flower In A Hurricane [From GTAVI: Original Score] (part. King Gizzard & The Lizard Wizard) | Justice, Tame Impala, SZA e Grand Theft Auto VI",
      "Tomara (Ao Vivo) | Pablo",
      "Um Centímetro | Toque Dez e Juninho Moraes",
      "O Que Eu Faço Amanhã (Ao Vivo) | Ferrugem",
      "Cê Tá Preparada (Ao Vivo) | Tayrone e Marilia Mendonça",
      "Resenha 075 - 3.0 (part. Petter Ferraz, Leozinho O Fofinho Do Arrocha, Erminio Felix e Levi Costa) | Thay Oliveira, íkaro Mendes, Wilson Castro e Gabriel Fidelis",
      "Peão Todo Tatuado | Jeninho e Mariana Fagundes",
      "Botadinha em Goiania (Ao Vivo) | igor ferrari",
      "Eu Me Apaixonei | Vitinho Imperador",
      "Página De Ex (Ao Vivo) | Mari Fernandez",
      "Amor Dos Outros (Ao Vivo) | Henrique & Juliano",
      "Saudade da Minha Terra / 60 Dias Apaixonado | Surra de Modão, Marlon, Junior Ferreira e Melão",
    ]),
    HOME_SHELF("Maiores sucessos de hoje", true, [
      "Reino | Get Worship, Get Records, Julliany Souza, Bruna Karla",
      "Arrocha e Seresta | Netto Brito, Natanzinho Lima, Heitor Costa",
      "Diretoria Brazil Hits | DG e Batidão Stronda, Zé Vaqueiro, Resenha 011",
      "Aparelhagem | Joelma, Manu Bahtidão, Gaby Amarantos",
      "Tremidão | Felipe Amorim, Nattan, Zé Felipe",
      "Hits do Momento | Marina Sena, Pedro Sampaio, Anitta, Luísa Sonza",
      "Funk Hits | MC Ryan SP, MC Hariel, DJ GBR",
      "Novidades da Semana | Liniker, Jão, Duda Beat, Terno Rei",
    ]),
    HOME_SHELF("Escolhas rápidas", false, [
      "Evidências (Ao Vivo) | Chitãozinho & Xororó",
      "Gravity | Josh Woodward",
      "Medida Certa - Ao Vivo | Jorge & Mateus",
      "Garota de Ipanema | Antônio Carlos Jobim, Vinicius de Moraes",
      "Tempo Perdido | Legião Urbana",
      "The Night We Met | Lord Huron",
      "Oceano | Djavan",
      "Ainda Bem | Marisa Monte",
      "Coração Partido (Corazón Partío) | Grupo Menos É Mais",
    ]),
    HOME_SHELF("Retrospectivas", true, ["Retrospectiva 2026 | ", "Retrospectiva 2025 | ", "Retrospectiva 2024 | "]),
    HOME_SHELF("Músicas calmas", true, [
      "Café da Manhã | Tiago Iorc, Anavitória, Melim",
      "Piano para Dormir | Yiruma, Ludovico Einaudi, Ólafur Arnalds",
      "Bossa Nova Essencial | João Gilberto, Nara Leão, Stan Getz",
      "Chuva | Rain Sounds",
      "Acústico | Nando Reis, Marisa Monte, Seu Jorge",
      "Lo-fi para Estudar | Lofi Girl, Idealism",
      "MPB no Fim de Tarde | Caetano Veloso, Gal Costa, Maria Bethânia",
    ]),
    HOME_SHELF("Mixes para você", true, [
      "Meu mix 1 | Terno Rei, O Terno, Boogarins",
      "Meu mix 2 | Lagum, Vitor Kley",
      "Meu mix 3 | Emicida, Criolo, Racionais MC's",
      "Meu mix 4 | Rita Lee, Os Mutantes",
      "Meu mix 5 | Djavan, Ivan Lins",
      "Meu mix 6 | Tim Maia, Jorge Ben Jor",
      "Meu mix 7 | Novos Baianos",
      "Mix de descobertas | Tulipa Ruiz, Céu",
    ]),
  ],
};
/** Os textos difíceis: títulos e nomes compridos, chinês, japonês, coreano e árabe. */
const HOME_WORDS: HomeState = {
  ...HOME_SHELVES,
  shelves: [
    HOME_SHELF("Porque você ouviu Chitãozinho & Xororó e Zezé Di Camargo & Luciano", true, [
      "The Dark Side of the Moon | Pink Floyd",
      "Saboteurs, um título comprido demais para caber | Josh Woodward",
      "Symphony No. 9 in D Minor | Orquestra Sinfônica do Estado de São Paulo, Marin Alsop",
      "Retrospectivas | Otorrinolaringologistas, Ana",
      "Bohemian Rhapsody (Remastered 2011) | Queen",
      "Álbum duplo | Álbum • Josh Woodward",
      "Supercalifragilisticexpialidocious | Julie Andrews, Dick Van Dyke",
    ]),
    HOME_SHELF("人気の曲", false, [
      "夜に駆ける | YOASOBI",
      "群青日和と長い長い曲の名前 | 東京事変、椎名林檎、宇多田ヒカル",
      "月亮代表我的心 | 鄧麗君、周杰倫、王菲",
      "봄날 | 방탄소년단, 아이유, 태연",
      "青花瓷 | 周杰倫",
      "Lemon | 米津玄師",
      "사랑을 했다 | iKON",
    ]),
    HOME_SHELF("أغاني اليوم", false, [
      "أنت عمري | أم كلثوم، محمد عبد الوهاب، عبد الحليم حافظ",
      "تملي معاك | عمرو دياب",
      "حبيبي يا نور العين | عمرو دياب، نانسي عجرم",
      "فيروزيات الصباح | فيروز، وديع الصافي، صباح",
      "على بابي واقف قمرين | ملحم بركات",
      "كيفك إنت | فيروز",
      "سألوني الناس | فيروز، زياد الرحباني",
    ]),
  ],
};
const HOME_BASE: Omit<PfbFixture, "name"> = { ...BASE, cover: null, title: "", artist: "", lines: [], hasTrack: false, surface: "home", home: HOME_SHELVES };

/** A música da primeira abertura, no verso `verse`, cantado até a metade. */
const DEMO_LINES = songLines("pt-BR") as FixtureLine[];
const demoAt = (verse: number) => ({ currentLineId: DEMO_LINES[verse].id, positionMs: DEMO_LINES[verse].timestampMs + 1_000 });
const DEMO_SONG = demoView("pt-BR", DEMO_LINES, "", songFrom(0));
const DEMO_BASE: Omit<PfbFixture, "name"> = { ...BASE, cover: COVERS.dark, title: DEMO_SONG.title!, artist: DEMO_SONG.artist!, lines: DEMO_LINES, durationMs: DEMO_SONG.clock!.durationMs, ...demoAt(2) };

export const PFB_FIXTURES: Record<string, PfbFixture> = {
  /** Tocando, na coluna (tela 1, 380×600): a letra grande à esquerda e o bloco de baixo. */
  "playing-column": { ...BASE, name: "playing-column", cover: COVERS.dark },
  /** Procurando a letra, dentro da coluna (tela 7): o anel e "Procurando a letra…", com o bloco de baixo. */
  "playing-resolving": { ...BASE, name: "playing-resolving", cover: COVERS.dark, lines: [], lyricsPhase: "resolving" },
  /** Letra sem tempo (tela 7): o selo "Letra sem sincronia" e todas as linhas em 85%, nenhuma atual. */
  "playing-unsynced": {
    ...BASE,
    name: "playing-unsynced",
    cover: COVERS.dark,
    synced: false,
    sync: { status: "unavailable", reason: "no-equivalent" },
  },
  /** O instrumental (tela 7): a linha anterior, as bolinhas e a próxima, no fluxo da letra. */
  "playing-instrumental": {
    ...BASE,
    name: "playing-instrumental",
    cover: COVERS.dark,
    lines: INSTRUMENTAL_LINES,
    currentLineId: INSTRUMENTAL_CURRENT_ID,
    positionMs: INSTRUMENTAL_POSITION_MS,
    durationMs: INSTRUMENTAL_DURATION_MS,
  },
  /** Karaokê por palavra: a linha com palavras ocupa a mesma caixa da linha só-texto. */
  "playing-words": { ...BASE, name: "playing-words", cover: COVERS.dark, lines: WORD_LINES, positionMs: 7_500 },
  /** A sincronia pelo áudio ouvindo: o selo trabalha na faixa reservada e a letra não pula. */
  "playing-syncing": { ...BASE, name: "playing-syncing", cover: COVERS.dark, sync: { status: "transcribing" } },
  /** A sincronia concluída sobre letra com tempo: o selo com ✓ (parado na galeria, sem depender do relógio). */
  "playing-sync-done": { ...BASE, name: "playing-sync-done", cover: COVERS.dark, sync: { status: "corrected" } },
  /** A linha auxiliar (plano 6): duas sob cada uma das três linhas do meio. */
  "playing-aux": { ...BASE, name: "playing-aux", cover: COVERS.dark, aux: AUX_LINES },
  /** Sem capa: o fundo de reserva, nunca preto chapado nem a capa da faixa anterior. */
  "playing-nocover": { ...BASE, name: "playing-nocover", cover: null },
  /** Título, artista e uma linha de 120 caracteres sem espaço: reticências no bloco, a letra quebra. */
  "playing-long": {
    ...BASE,
    name: "playing-long",
    cover: COVERS.dark,
    title: "Gravity (Live at the Old Cathedral, Remastered Extended Version with the Full Choir)",
    artist: "Josh Woodward and the Very Long Name of a Band That Never Ends",
    lines: LONG_LINES,
  },
  /** A primeira linha atual, na coluna: no lugar da linha de cima, a segunda na âncora. */
  "playing-first": { ...BASE, ...FIRST, name: "playing-first", cover: COVERS.dark },
  /** O começo com a primeira linha em quatro fileiras: começa no fim do esmaecimento, a segunda abaixo da âncora. */
  "playing-first-long": { ...BASE, ...FIRST, name: "playing-first-long", cover: COVERS.dark, lines: FIRST_LONG_LINES },
  /** O começo com linhas auxiliares na primeira e na segunda linha. */
  "playing-first-aux": { ...BASE, ...FIRST, name: "playing-first-aux", cover: COVERS.dark, aux: FIRST_AUX },
  /** O começo de uma letra da direita para a esquerda, a primeira linha numa fileira. */
  "playing-first-rtl": { ...BASE, ...FIRST, name: "playing-first-rtl", cover: COVERS.dark, lines: [{ ...RTL_LINES[0], text: "הכובד מושך אותו" }, ...RTL_LINES.slice(1)] },
  /** A introdução instrumental: as bolinhas no lugar da linha de cima, a primeira linha na âncora. */
  "playing-intro": {
    ...BASE,
    name: "playing-intro",
    cover: COVERS.dark,
    lines: INTRO_LINES,
    currentLineId: INTRO_ROW_ID,
    positionMs: 5_000,
    durationMs: INTRO_DURATION_MS,
  },
  /** A linha atual em três fileiras: a seguinte inteira, e o fade começa embaixo dela. */
  "playing-three-rows": { ...BASE, name: "playing-three-rows", cover: COVERS.dark, lines: THREE_ROW_LINES },
  /** Uma coluna numa janela quadrada: as linhas vão da barra de cima ao bloco de baixo e somem aos poucos nas duas pontas. */
  "playing-square": { ...BASE, name: "playing-square", cover: COVERS.dark, lines: SQUARE_LINES },
  /** Letra da direita para a esquerda: cada linha alinha ao início dela (`dir="auto"`). */
  "playing-rtl": { ...BASE, name: "playing-rtl", cover: COVERS.dark, lines: RTL_LINES },
  "playing-arabic": { ...BASE, name: "playing-arabic", cover: COVERS.dark, lines: ARABIC_LINES, language: "ar" },
  "playing-wide-arabic": { ...BASE, name: "playing-wide-arabic", cover: COVERS.dark, coverIsImage: true, surface: "twoColumn", lines: ARABIC_LINES, language: "ar" },
  /** Tocando, lado a lado (tela 2, 820×560): a capa nítida à esquerda e a letra grande à direita. */
  "playing-wide": { ...BASE, name: "playing-wide", cover: COVERS.dark, coverIsImage: true, surface: "twoColumn", lines: SONG_LINES },
  /** O lado a lado com a sincronia pelo áudio em curso: o selo na faixa reservada da letra. */
  "playing-wide-syncing": {
    ...BASE,
    name: "playing-wide-syncing",
    cover: COVERS.dark,
    coverIsImage: true,
    surface: "twoColumn",
    synced: false,
    sync: { status: "downloading-audio" },
  },
  /** O lado a lado com título e artista longos e uma linha sem espaço: reticências sob a capa, a letra quebra. */
  "playing-wide-long": {
    ...BASE,
    name: "playing-wide-long",
    cover: COVERS.dark,
    coverIsImage: true,
    surface: "twoColumn",
    title: "Gravity (Live at the Old Cathedral, Remastered Extended Version with the Full Choir)",
    artist: "Josh Woodward and the Very Long Name of a Band That Never Ends",
    lines: LONG_LINES,
  },
  /** O lado a lado sem o nome do artista: a linha dele fica, e a faixa sob os controles não cresce. */
  "playing-wide-no-artist": { ...BASE, name: "playing-wide-no-artist", cover: COVERS.dark, coverIsImage: true, surface: "twoColumn", artist: "", lines: SONG_LINES },
  /** A primeira linha atual, no lado a lado. */
  "playing-wide-first": { ...BASE, ...FIRST, name: "playing-wide-first", cover: COVERS.dark, coverIsImage: true, surface: "twoColumn", lines: SONG_LINES },
  /** O lado a lado no meio da música: todas as linhas que cabem acima da atual. */
  "playing-wide-deep": { ...BASE, ...DEEP, name: "playing-wide-deep", cover: COVERS.dark, coverIsImage: true, surface: "twoColumn" },
  /** Janela larga e baixa demais para a capa (820×300): a disposição da coluna, que tem o bloco de baixo. */
  "playing-wide-short": { ...BASE, name: "playing-wide-short", cover: COVERS.dark, coverIsImage: true, surface: "twoColumn" },
  /** Sem `surface` forçada: a superfície sai do tamanho da janela (a troca entre a coluna e o lado a lado). */
  "playing-auto": { ...BASE, name: "playing-auto", cover: COVERS.dark, coverIsImage: true, lines: SONG_LINES },
  /** A barra (tela 4, 420×70): a linha atual e a próxima, o transporte sempre à vista e o progresso por dentro. */
  dock: { ...BASE, name: "dock", cover: COVERS.dark, surface: "dock" },
  /** A barra com uma linha longa demais para o espaço: reticências antes do transporte. */
  "dock-long": { ...BASE, name: "dock-long", cover: COVERS.dark, surface: "dock", lines: DOCK_LONG_LINES },
  /** O verso que não cabe em palavras, já na segunda fileira. */
  "dock-long-words": { ...BASE, name: "dock-long-words", cover: COVERS.dark, surface: "dock", lines: DOCK_LONG_WORDS, positionMs: 7_100 },
  /** O último verso, que não cabe e não tem próximo: a segunda fileira ainda o termina. */
  "dock-long-last": { ...BASE, name: "dock-long-last", cover: COVERS.dark, surface: "dock", lines: [PFB_LINES[0], PFB_LINES[1], { ...PFB_LINES[2], text: "Everything falls into place at the end of the night" }] },
  /** Um verso que cabe, com o próximo embaixo. */
  "dock-short": { ...BASE, name: "dock-short", cover: COVERS.dark, surface: "dock", currentLineId: "l2" },
  /** Da direita para a esquerda, cortado: o começo do verso fica, e o fim dele vai para baixo. */
  "dock-rtl": { ...BASE, name: "dock-rtl", cover: COVERS.dark, surface: "dock", lines: RTL_LINES, currentLineId: "l5", positionMs: 12_500 },
  "dock-arabic": { ...BASE, name: "dock-arabic", cover: COVERS.dark, surface: "dock", lines: ARABIC_LINES, language: "ar", currentLineId: "l1" },
  /** A barra larga (820×70): a linha atual cabe inteira. */
  "dock-wide": { ...BASE, name: "dock-wide", cover: COVERS.dark, surface: "dock" },
  /** A barra no instrumental: as bolinhas no lugar da linha, com a próxima embaixo. */
  "dock-instrumental": {
    ...BASE,
    name: "dock-instrumental",
    cover: COVERS.dark,
    surface: "dock",
    lines: INSTRUMENTAL_LINES,
    currentLineId: INSTRUMENTAL_CURRENT_ID,
    positionMs: INSTRUMENTAL_POSITION_MS,
    durationMs: INSTRUMENTAL_DURATION_MS,
  },
  /** A faixa sobre o vídeo do navegador: uma linha, a mais longa dos testes, as palavras, o vão e a letra a caminho. */
  attached: { ...BASE, name: "attached", cover: COVERS.dark, surface: "attached" },
  "attached-long": { ...BASE, name: "attached-long", cover: COVERS.dark, surface: "attached", lines: DOCK_LONG_LINES },
  "attached-rtl": { ...BASE, name: "attached-rtl", cover: COVERS.dark, surface: "attached", lines: RTL_LINES },
  "attached-words": { ...BASE, name: "attached-words", cover: COVERS.dark, surface: "attached", lines: WORD_LINES, positionMs: 7_600 },
  "attached-instrumental": {
    ...BASE,
    name: "attached-instrumental",
    cover: COVERS.dark,
    surface: "attached",
    lines: INSTRUMENTAL_LINES,
    currentLineId: INSTRUMENTAL_CURRENT_ID,
    positionMs: INSTRUMENTAL_POSITION_MS,
    durationMs: INSTRUMENTAL_DURATION_MS,
  },
  "attached-loading": { ...BASE, name: "attached-loading", cover: COVERS.dark, surface: "attached", lines: [], lyricsPhase: "resolving" },
  /** A barra travada sem música: capa vazia, "Nada tocando" e só o expandir. */
  "dock-idle": { ...BASE, name: "dock-idle", cover: null, title: "", artist: "", hasTrack: false, surface: "dock" },
  /** Nada tocando (tela 5, 320×528): a capa vazia, os dois textos e o botão do YouTube. */
  /** O Início: as prateleiras, com uma música tocando, entrando, falhou e ainda sem nada. */
  home: { ...HOME_BASE, name: "home" },
  "home-song": { ...HOME_BASE, name: "home-song", title: "Gravity", artist: "Josh Woodward", cover: COVERS.dark, hasTrack: true },
  "home-song-account": { ...HOME_BASE, name: "home-song-account", title: "Gravity", artist: "Josh Woodward", cover: COVERS.dark, hasTrack: true, home: { ...HOME_SHELVES, signedIn: true } },
  "home-signed-in": { ...HOME_BASE, name: "home-signed-in", home: { ...HOME_SHELVES, signedIn: true } },
  "home-grid": { ...HOME_BASE, name: "home-grid", home: { ...HOME_SHELVES, signedIn: true, shelves: [HOME_GRID, ...HOME_SHELVES.shelves] } },
  "home-full": { ...HOME_BASE, name: "home-full", home: HOME_FULL },
  "home-full-song": { ...HOME_BASE, name: "home-full-song", title: "Evidências (Ao Vivo em São Paulo)", artist: "Chitãozinho & Xororó, Zezé Di Camargo & Luciano", cover: COVERS.dark, hasTrack: true, home: { ...HOME_FULL, signedIn: true } },
  /** O mesmo, com o que o Início diz embaixo: tem lugar próprio, e as prateleiras ficam com o resto. */
  "home-full-update": { ...HOME_BASE, name: "home-full-update", home: { ...HOME_FULL, update: { kind: "available", version: "0.2.0" } } },
  "home-full-update-ready": { ...HOME_BASE, name: "home-full-update-ready", home: { ...HOME_FULL, update: { kind: "ready", version: "0.2.0" } } },
  "home-full-song-update": { ...HOME_BASE, name: "home-full-song-update", title: "Evidências (Ao Vivo em São Paulo)", artist: "Chitãozinho & Xororó, Zezé Di Camargo & Luciano", cover: COVERS.dark, hasTrack: true, home: { ...HOME_FULL, signedIn: true, update: { kind: "available", version: "0.2.0" } } },
  "home-full-song-update-ready": { ...HOME_BASE, name: "home-full-song-update-ready", title: "Evidências (Ao Vivo em São Paulo)", artist: "Chitãozinho & Xororó, Zezé Di Camargo & Luciano", cover: COVERS.dark, hasTrack: true, home: { ...HOME_FULL, signedIn: true, update: { kind: "ready", version: "0.2.0" } } },
  "home-full-list-failed": { ...HOME_BASE, name: "home-full-list-failed", home: { ...HOME_FULL, failed: HOME_ITEM("PLa", "2026", COVERS.light, "") } },
  "home-full-song-list-failed": { ...HOME_BASE, name: "home-full-song-list-failed", title: "Evidências (Ao Vivo em São Paulo)", artist: "Chitãozinho & Xororó, Zezé Di Camargo & Luciano", cover: COVERS.dark, hasTrack: true, home: { ...HOME_FULL, signedIn: true, failed: HOME_ITEM("PLa", "2026", COVERS.light, "") } },
  "home-full-still-in": { ...HOME_BASE, name: "home-full-still-in", home: { ...HOME_FULL, stillIn: true } },
  "home-full-song-still-in": { ...HOME_BASE, name: "home-full-song-still-in", title: "Evidências (Ao Vivo em São Paulo)", artist: "Chitãozinho & Xororó, Zezé Di Camargo & Luciano", cover: COVERS.dark, hasTrack: true, home: { ...HOME_FULL, signedIn: true, stillIn: true } },
  "home-words": { ...HOME_BASE, name: "home-words", home: HOME_WORDS },
  "home-words-song": { ...HOME_BASE, name: "home-words-song", title: "群青日和と長い長い曲の名前", artist: "東京事変、椎名林檎、宇多田ヒカル", cover: COVERS.dark, hasTrack: true, home: HOME_WORDS },
  "home-found": { ...HOME_BASE, name: "home-found", title: "Gravity", artist: "Josh Woodward", cover: COVERS.dark, hasTrack: true, home: { ...HOME_SHELVES, search: { query: "josh woodward", results: YT_RESULTS } } },
  "home-found-nothing": { ...HOME_BASE, name: "home-found-nothing", home: { ...HOME_SHELVES, search: { query: "xqzvk", results: [] } } },
  "home-short": { ...HOME_BASE, name: "home-short", home: HOME_SHORT },
  "home-short-list-failed": { ...HOME_BASE, name: "home-short-list-failed", home: { ...HOME_SHORT, failed: HOME_ITEM("PLa", "2026", COVERS.light, "") } },
  "home-still-in": { ...HOME_BASE, name: "home-still-in", home: { ...HOME_SHELVES, signedIn: true, stillIn: true } },
  /** O menu num desktop sem bandeja: com conta e sem, e com uma música embaixo. */
  "home-menu": { ...HOME_BASE, name: "home-menu", menu: { romanize: true, checkUpdates: true }, home: { ...HOME_SHELVES, signedIn: true } },
  "home-menu-out": { ...HOME_BASE, name: "home-menu-out", menu: { romanize: false, checkUpdates: true }, title: "Gravity", artist: "Josh Woodward", cover: COVERS.dark, hasTrack: true, home: HOME_SHELVES },
  /** A versão nova: a do `.deb`, e a que espera o Linea sair (Windows e AppImage). */
  "home-update": { ...HOME_BASE, name: "home-update", home: { ...HOME_SHELVES, signedIn: true, update: { kind: "available", version: "0.2.0" } } },
  "home-update-ready": { ...HOME_BASE, name: "home-update-ready", title: "Gravity", artist: "Josh Woodward", cover: COVERS.dark, hasTrack: true, home: { ...HOME_SHELVES, signedIn: true, update: { kind: "ready", version: "0.2.0" } } },
  /** Uma lista que não abriu. */
  "home-list-failed": { ...HOME_BASE, name: "home-list-failed", title: "Gravity", artist: "Josh Woodward", cover: COVERS.dark, hasTrack: true, home: { ...HOME_SHELVES, signedIn: true, failed: HOME_ITEM("PLa", "2026", COVERS.light, "") } },
  /** A fila aberta no Início: no lugar das prateleiras, sobre a barra da música. */
  "home-queue": { ...HOME_BASE, name: "home-queue", title: "Gravity", artist: "Josh Woodward", cover: COVERS.dark, hasTrack: true, regular: automaticQueue({ automatic: 4 }) },
  "home-failed": { ...HOME_BASE, name: "home-failed", home: { ...HOME_SHELVES, shelves: [], error: "network" } },
  "home-sheet": { ...HOME_BASE, name: "home-sheet", signIn: "opening" },
  "home-sheet-failed": { ...HOME_BASE, name: "home-sheet-failed", signIn: "failed" },
  "home-sheet-company": { ...HOME_BASE, name: "home-sheet-company", signIn: "company" },
  /** A pergunta de consentimento do YouTube: o Início que espera por ela, a folha, e a música que ela segura. */
  "home-consent": { ...HOME_BASE, name: "home-consent", home: { ...HOME_SHELVES, shelves: [], error: "consent" } },
  "home-consent-sheet": { ...HOME_BASE, name: "home-consent-sheet", signIn: "opening", sheetOf: "consent", home: { ...HOME_SHELVES, shelves: [], error: "consent" } },
  "home-loading": { ...HOME_BASE, name: "home-loading", home: { ...HOME_SHELVES, shelves: [] } },
  /** A primeira abertura: a marca, a linha que ela vira e se abre, a música do Linea em cada forma e "Seus players". */
  "onboarding-mark": { ...DEMO_BASE, name: "onboarding-mark", surface: "twoColumn", onboarding: { ink: 2_000 } },
  "onboarding-line": { ...DEMO_BASE, name: "onboarding-line", surface: "twoColumn", onboarding: { ink: 3_050 } },
  "onboarding-opens": { ...DEMO_BASE, name: "onboarding-opens", surface: "twoColumn", onboarding: { ink: 3_960 } },
  "onboarding-two": { ...DEMO_BASE, name: "onboarding-two", surface: "twoColumn", onboarding: {} },
  "onboarding-one": { ...DEMO_BASE, name: "onboarding-one", surface: "oneColumn", ...demoAt(3), onboarding: {} },
  "onboarding-bar": { ...DEMO_BASE, name: "onboarding-bar", surface: "dock", ...demoAt(4), onboarding: {} },
  "onboarding-places": { ...DEMO_BASE, name: "onboarding-places", surface: "twoColumn", ...demoAt(8), onboarding: { places: true } },
  "onboarding-places-one": { ...DEMO_BASE, name: "onboarding-places-one", surface: "oneColumn", ...demoAt(8), onboarding: { places: true, offer: "new" } },
  /** Com a extensão na loja, e a conta já conectada. */
  "onboarding-places-store": { ...DEMO_BASE, name: "onboarding-places-store", surface: "twoColumn", ...demoAt(8), onboarding: { places: true, offer: "new", account: "in" } },
  "onboarding-sheet": { ...DEMO_BASE, name: "onboarding-sheet", surface: "twoColumn", ...demoAt(8), signIn: "opening", onboarding: { places: true } },
  idle: { ...BASE, name: "idle", cover: null, title: "", artist: "", lines: [], hasTrack: false, surface: "idle" },
  "idle-extension": { ...BASE, name: "idle-extension", cover: null, title: "", artist: "", lines: [], hasTrack: false, surface: "idle", invited: true },
  /** Sem letra (tela 6, 320×528): a capa nítida no topo, os ícones sobre ela, e "Sem letra para esta música". */
  nolyrics: { ...BASE, name: "nolyrics", cover: COVERS.dark, title: "Let It In", positionMs: 48_000, durationMs: 230_000, lines: [], lyricsPhase: "none" },
  /** A letra não carregou: "A letra não carregou" e a pílula "Tentar de novo". */
  "nolyrics-stalled": {
    ...BASE,
    name: "nolyrics-stalled",
    cover: COVERS.dark,
    title: "Let It In",
    positionMs: 48_000,
    durationMs: 230_000,
    lines: [],
    lyricsPhase: "none",
    noLyricsCause: "stalled",
  },
  /** "Tentar de novo" em curso: o indicador e "Tentando de novo…" na linha de estado, a pílula travada. */
  "nolyrics-retrying": {
    ...BASE,
    name: "nolyrics-retrying",
    cover: COVERS.dark,
    title: "Let It In",
    positionMs: 48_000,
    durationMs: 230_000,
    lines: [],
    lyricsPhase: "none",
    noLyricsCause: "stalled",
    retrying: true,
  },
  /** A busca da barra sobre a tela sem letra: de 48 px até o título, no lugar da capa. */
  "nolyrics-search": {
    ...BASE,
    name: "nolyrics-search",
    cover: COVERS.dark,
    title: "Let It In",
    positionMs: 48_000,
    durationMs: 230_000,
    lines: [],
    lyricsPhase: "none",
    regular: { query: "josh woodward", results: YT_RESULTS },
  },
  /** Sem letra e sem capa: a capa vazia (branco 8% com a nota), nunca preto chapado. */
  "nolyrics-nocover": {
    ...BASE,
    name: "nolyrics-nocover",
    cover: null,
    title: "Let It In",
    positionMs: 48_000,
    durationMs: 230_000,
    lines: [],
    lyricsPhase: "none",
  },
  /** A superfície `youtube` larga: letra ao lado do vídeo (1100×600). */
  "youtube-beside-lyrics": { ...BASE, name: "youtube-beside-lyrics", cover: COVERS.dark, surface: "youtube", lines: SONG_LINES, youtube: YT_PLAYING },
  /** A letra ao lado do vídeo com a primeira linha atual (960×600, a janela do dono): nada acima dela. */
  "youtube-beside-first": { ...BASE, ...FIRST, name: "youtube-beside-first", cover: COVERS.dark, surface: "youtube", youtube: YT_PLAYING, lines: FIRST_SHORT_LINES },
  /** O mesmo começo com a primeira linha de sempre, que quebra em duas fileiras ali: presa no fim do esmaecimento. */
  "youtube-beside-first-long": { ...BASE, ...FIRST, name: "youtube-beside-first-long", cover: COVERS.dark, surface: "youtube", lines: FIRST_LONG_LINES, youtube: YT_PLAYING },
  /** A linha de cima da atual em duas e em três fileiras, ao lado do vídeo: as últimas fileiras dela aparecem sob o selo. */
  "youtube-above-two": { ...BASE, name: "youtube-above-two", cover: COVERS.dark, surface: "youtube", lines: ABOVE_TWO, youtube: YT_PLAYING },
  "youtube-above-three": { ...BASE, name: "youtube-above-three", cover: COVERS.dark, surface: "youtube", lines: ABOVE_THREE, youtube: YT_PLAYING },
  /** A letra ao lado do vídeo no meio da música: todas as linhas que cabem acima da atual. */
  /** The two on the clip, as with its cover: word by word, and the dots. */
  "youtube-words": { ...BASE, name: "youtube-words", cover: COVERS.dark, surface: "youtube", lines: WORD_LINES, positionMs: 7_500, youtube: YT_PLAYING },
  "youtube-instrumental": {
    ...BASE,
    name: "youtube-instrumental",
    cover: COVERS.dark,
    surface: "youtube",
    youtube: YT_PLAYING,
    lines: INSTRUMENTAL_LINES,
    currentLineId: INSTRUMENTAL_CURRENT_ID,
    positionMs: INSTRUMENTAL_POSITION_MS,
    durationMs: INSTRUMENTAL_DURATION_MS,
  },
  "youtube-beside-deep": { ...BASE, ...DEEP, name: "youtube-beside-deep", cover: COVERS.dark, surface: "youtube", youtube: YT_PLAYING },
  /** O mesmo com o selo na faixa dele: a letra derrete sob o selo, nunca atrás dele. */
  "youtube-beside-deep-pill": { ...BASE, ...DEEP, name: "youtube-beside-deep-pill", cover: COVERS.dark, surface: "youtube", sync: { status: "downloading-audio" }, youtube: YT_PLAYING },
  /** A superfície `youtube` alta: letra embaixo do vídeo (520×700). */
  "youtube-below-lyrics": { ...BASE, name: "youtube-below-lyrics", cover: COVERS.dark, surface: "youtube", lines: SONG_LINES, youtube: YT_PLAYING },
  /** A busca com resultados (linhas soltas com a capa quadrada da música ou o quadro 16:9 do vídeo), ao lado do vídeo e embaixo dele (a mesma, na janela mínima). */
  "youtube-beside-search": { ...BASE, name: "youtube-beside-search", cover: COVERS.dark, surface: "youtube", youtube: YT_SEARCH },
  "youtube-below-search": { ...BASE, name: "youtube-below-search", cover: COVERS.dark, surface: "youtube", youtube: YT_SEARCH },
  /** Os estados da busca (tela 10): buscando, nada encontrado, sem rede e a busca mudou. */
  "youtube-search-searching": { ...BASE, name: "youtube-search-searching", cover: COVERS.dark, surface: "youtube", youtube: YT_SEARCH_STATES.searching },
  "youtube-search-nothing": { ...BASE, name: "youtube-search-nothing", cover: COVERS.dark, surface: "youtube", youtube: YT_SEARCH_STATES.nothing },
  "youtube-search-offline": { ...BASE, name: "youtube-search-offline", cover: COVERS.dark, surface: "youtube", youtube: YT_SEARCH_STATES.offline },
  "youtube-search-changed": { ...BASE, name: "youtube-search-changed", cover: COVERS.dark, surface: "youtube", youtube: YT_SEARCH_STATES.changed },
  /** A fila em seções (tela 9), ao lado do vídeo e embaixo dele, e a fila vazia. */
  "youtube-beside-queue": { ...BASE, name: "youtube-beside-queue", cover: COVERS.dark, surface: "youtube", youtube: YT_QUEUE_LIST },
  "youtube-below-queue": { ...BASE, name: "youtube-below-queue", cover: COVERS.dark, surface: "youtube", youtube: YT_QUEUE_LIST },
  /** Letra sem tempo (como a `playing-unsynced`): o selo "Letra sem sincronia" e todas as linhas, nenhuma destacada. */
  "youtube-lyrics-unsynced": {
    ...BASE,
    name: "youtube-lyrics-unsynced",
    cover: COVERS.dark,
    surface: "youtube",
    synced: false,
    sync: { status: "unavailable", reason: "no-equivalent" },
    youtube: YT_PLAYING,
  },
  /** Letra sem tempo enquanto a sincronia pelo áudio ouve a música (lote 2, quadro 5): o selo "Sincronizando" com o anel girando (decisão do dono, 2026-12-17). */
  "youtube-lyrics-syncing": {
    ...BASE,
    name: "youtube-lyrics-syncing",
    cover: COVERS.dark,
    surface: "youtube",
    synced: false,
    sync: { status: "transcribing" },
    youtube: YT_PLAYING,
  },
  /** A sincronia preparando o modelo, com a porcentagem: o anel do selo se enche até ela em vez de girar. */
  "youtube-lyrics-syncing-percent": {
    ...BASE,
    name: "youtube-lyrics-syncing-percent",
    cover: COVERS.dark,
    surface: "youtube",
    synced: false,
    sync: { status: "preparing", percent: 42 },
    youtube: YT_PLAYING,
  },
  /** A sincronia concluída (tela 11): o selo com ✓ na faixa reservada (parado na galeria, sem depender do relógio). */
  "youtube-sync-done": { ...BASE, name: "youtube-sync-done", cover: COVERS.dark, surface: "youtube", sync: { status: "corrected" }, youtube: YT_PLAYING },
  /** Os estados do player (tela 11), na linha de informação sob o vídeo, com o retângulo do vídeo intacto. */
  /** Carregando porque se pediu para tocar: o transporte mostra a intenção (⏸), como no desenho e no YouTube. */
  "youtube-loading": { ...BASE, name: "youtube-loading", cover: COVERS.dark, surface: "youtube", isPlaying: true, youtube: YT_LOADING },
  "youtube-consent": { ...BASE, name: "youtube-consent", cover: COVERS.dark, surface: "youtube", isPlaying: false, youtube: { ...YT_PLAYING, status: { status: "failed", reason: "ytmusic-consent" } } },
  "youtube-failed": { ...BASE, name: "youtube-failed", cover: COVERS.dark, surface: "youtube", isPlaying: false, youtube: YT_FAILED },
  "youtube-blocked": { ...BASE, name: "youtube-blocked", cover: COVERS.dark, surface: "youtube", isPlaying: false, youtube: YT_BLOCKED },
  /** Os estados vazios do painel da letra ao lado do vídeo: buscando, sem letra, não carregou e tentando de novo. */
  "youtube-lyrics-resolving": { ...BASE, name: "youtube-lyrics-resolving", cover: COVERS.dark, surface: "youtube", lines: [], lyricsPhase: "resolving", youtube: YT_PLAYING },
  "youtube-nolyrics": { ...BASE, name: "youtube-nolyrics", cover: COVERS.dark, surface: "youtube", lines: [], lyricsPhase: "none", positionMs: 81_000, durationMs: 214_000, youtube: YT_NO_LYRICS },
  /** Sem letra e sem próximas na fila: só a frase. */
  "youtube-nolyrics-alone": {
    ...BASE,
    name: "youtube-nolyrics-alone",
    cover: COVERS.dark,
    surface: "youtube",
    lines: [],
    lyricsPhase: "none",
    youtube: { ...YT_NO_LYRICS, queue: YT_NO_LYRICS.queue.slice(0, 1) },
  },
  "youtube-lyrics-stalled": {
    ...BASE,
    name: "youtube-lyrics-stalled",
    cover: COVERS.dark,
    surface: "youtube",
    lines: [],
    lyricsPhase: "none",
    noLyricsCause: "stalled",
    youtube: YT_PLAYING,
  },
  "youtube-lyrics-retrying": {
    ...BASE,
    name: "youtube-lyrics-retrying",
    cover: COVERS.dark,
    surface: "youtube",
    lines: [],
    lyricsPhase: "none",
    noLyricsCause: "stalled",
    retrying: true,
    youtube: YT_PLAYING,
  },
  /** A janela mínima do modo (480×536): o vídeo de 480×270, a linha de informação e a letra num painel de 146. */
  "youtube-min": { ...BASE, name: "youtube-min", cover: COVERS.dark, surface: "youtube", lines: SONG_LINES, youtube: YT_PLAYING },
  /** Na janela mínima, uma linha atual de quatro fileiras, que toma a área toda: inteira até o pé, sem derreter. */
  "youtube-min-tall": { ...BASE, name: "youtube-min-tall", cover: COVERS.dark, surface: "youtube", lines: FOUR_ROW_LINES, youtube: YT_PLAYING },
  /** Título, canal e uma linha de 120 caracteres sem espaço: reticências na linha de informação, a letra quebra no painel. */
  "youtube-long": { ...BASE, name: "youtube-long", cover: COVERS.dark, surface: "youtube", lines: LONG_LINES, youtube: YT_LONG },
  /** A busca da barra na janela comum, na coluna (tela 10): no retângulo da letra, embaixo da barra, com o bloco de baixo à vista. */
  "playing-search": {
    ...BASE,
    name: "playing-search",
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
  /** A fila do Linea na janela comum, na coluna (o ≡ da barra): no retângulo da letra, como a busca, com o bloco de baixo à vista. */
  "playing-queue": {
    ...BASE,
    name: "playing-queue",
    cover: COVERS.dark,
    coverIsImage: true,
    regular: { panel: "queue", queue: { items: YT_QUEUE_LIST.queue, current: YT_QUEUE_LIST.current } },
  },
  /** A reprodução automática: com músicas parecidas, e a seção sem nenhuma em cada situação. */
  "queue-automatic": { ...BASE, name: "queue-automatic", cover: COVERS.dark, coverIsImage: true, regular: automaticQueue({ automatic: 4 }) },
  "queue-automatic-loading": { ...BASE, name: "queue-automatic-loading", cover: COVERS.dark, coverIsImage: true, regular: automaticQueue({ radio: "loading" }) },
  "queue-automatic-empty": { ...BASE, name: "queue-automatic-empty", cover: COVERS.dark, coverIsImage: true, regular: automaticQueue({ radio: "empty" }) },
  "queue-automatic-failed": { ...BASE, name: "queue-automatic-failed", cover: COVERS.dark, coverIsImage: true, regular: automaticQueue({ radio: "failed" }) },
  "queue-automatic-off": { ...BASE, name: "queue-automatic-off", cover: COVERS.dark, coverIsImage: true, regular: automaticQueue({ autoplay: false }) },
  "youtube-queue-automatic": { ...BASE, name: "youtube-queue-automatic", cover: COVERS.dark, surface: "youtube", youtube: { ...YT_PLAYING, tab: "queue", queue: AUTOMATIC_QUEUE, current: 1, radio: { automatic: 4 } } },
  /** "Música | Vídeo" na barra, com letra e sem. */
  "playing-clip-choice": { ...BASE, name: "playing-clip-choice", cover: COVERS.dark, coverIsImage: true, regular: WITH_CLIP },
  "nolyrics-clip-choice": { ...BASE, name: "nolyrics-clip-choice", cover: COVERS.dark, title: "Let It In", positionMs: 48_000, durationMs: 230_000, lines: [], lyricsPhase: "none", regular: WITH_CLIP },
  /** O volume, com o texto e os tamanhos do desenho aprovado (direção A): nas duas alturas, na barra, mudo e sem volume que mude. */
  "playing-volume": { ...VOLUME_BASE, name: "playing-volume", ...volumeAt(3) },
  "playing-wide-volume": { ...VOLUME_BASE, name: "playing-wide-volume", surface: "twoColumn", ...volumeAt(5) },
  "dock-volume": { ...VOLUME_BASE, name: "dock-volume", surface: "dock", ...volumeAt(5) },
  "playing-muted": { ...VOLUME_BASE, name: "playing-muted", ...volumeAt(3), volume: 0 },
  "playing-volume-unasked": { ...VOLUME_BASE, name: "playing-volume-unasked", ...volumeAt(3), volume: "unasked" },
  "playing-no-volume": { ...VOLUME_BASE, name: "playing-no-volume", ...volumeAt(3), volume: null },
  /** Com uma música depois dela, para a que não agradou ter para onde ir. */
  "playing-rated": { ...VOLUME_BASE, name: "playing-rated", ...volumeAt(3), regular: WITH_NEXT },
  "playing-wide-rated": { ...VOLUME_BASE, name: "playing-wide-rated", surface: "twoColumn", ...volumeAt(5), regular: WITH_NEXT },
  "dock-rated": { ...VOLUME_BASE, name: "dock-rated", surface: "dock", ...volumeAt(5), regular: WITH_NEXT },
  /** A mesma escolha com a casa ao lado, como o app a tem: a barra com todos os botões. */
  "playing-all-buttons": { ...BASE, name: "playing-all-buttons", cover: COVERS.dark, coverIsImage: true, regular: WITH_CLIP, withHome: true },
  "playing-no-choice": { ...BASE, name: "playing-no-choice", cover: COVERS.dark, coverIsImage: true, withHome: true },
  "nolyrics-all-buttons": { ...BASE, name: "nolyrics-all-buttons", cover: COVERS.dark, title: "Let It In", positionMs: 48_000, durationMs: 230_000, lines: [], lyricsPhase: "none", regular: WITH_CLIP, withHome: true },
  /** A fila que parou num item que não toca: "Remover" nele, no lugar do equalizador. */
  "playing-queue-blocked": { ...BASE, name: "playing-queue-blocked", title: "The Key", cover: COVERS.addressedToTheStars, coverIsImage: true, regular: { panel: "queue", queue: { items: YT_QUEUE_LIST.queue, current: 2 } } },
  /** A fila que pulou um item que não toca: ele está entre os já tocados. */
  "playing-queue-skipped": { ...BASE, name: "playing-queue-skipped", title: "Let It In", cover: COVERS.ashes, coverIsImage: true, regular: { panel: "queue", queue: { items: YT_QUEUE_LIST.queue, current: 3 } } },
  /** A fila sem nada nela. */
  "playing-queue-empty": { ...BASE, name: "playing-queue-empty", cover: COVERS.dark, coverIsImage: true, regular: { panel: "queue", queue: { items: [], current: null } } },
  /** A mesma fila no lado a lado: dona da coluna da direita. */
  "playing-wide-queue": {
    ...BASE,
    name: "playing-wide-queue",
    cover: COVERS.dark,
    coverIsImage: true,
    surface: "twoColumn",
    regular: { panel: "queue", queue: { items: YT_QUEUE_LIST.queue, current: YT_QUEUE_LIST.current } },
  },
  /** A fila sobre a tela sem letra: de 48 px até o título, no lugar da capa, como a busca. */
  "nolyrics-queue": {
    ...BASE,
    name: "nolyrics-queue",
    cover: COVERS.dark,
    title: "Let It In",
    positionMs: 48_000,
    durationMs: 230_000,
    lines: [],
    lyricsPhase: "none",
    regular: { panel: "queue", queue: { items: YT_QUEUE_LIST.queue, current: YT_QUEUE_LIST.current } },
  },
  /** A fila sobre a tela sem nada tocando: no lugar do texto dela, como a busca. */
  "idle-queue": {
    ...BASE,
    name: "idle-queue",
    cover: COVERS.dark,
    surface: "idle",
    regular: { panel: "queue", queue: { items: YT_QUEUE_LIST.queue, current: YT_QUEUE_LIST.current } },
  },
  /** A mesma busca em duas colunas, no lado a lado: dona da coluna da direita. */
  "playing-wide-search": {
    ...BASE,
    name: "playing-wide-search",
    cover: COVERS.dark,
    coverIsImage: true,
    surface: "twoColumn",
    regular: { query: "josh woodward", results: YT_RESULTS },
  },
};

/** The cover a fixture wears: the dark and the light of the drawings, the generated near-white one, or the generated 16:9 thumbnail. */
export type Tone = "dark" | "light" | "white" | "thumbnail";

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
