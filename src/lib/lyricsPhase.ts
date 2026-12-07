// Origem: lyric-overlay-plus 346c2e17:src/lib/lyricsPhase.ts
/**
 * As fases da resolução da letra, a CAUSA de não haver letra, e a decisão de
 * qual estado desenhar.
 *
 * GÊMEOS EM SWIFT:
 * - `floating-native/Sources/LineaFloating/Models.swift` (`enum LyricsPhase`)
 * - `floating-native/Sources/LineaFloating/FloatingHostViewModel.swift`
 *   (`NoLyricsCause` + a máquina `beginResolving`/`markFound`/`scheduleNone`)
 * - `floating-native/Sources/LineaFloating/FloatingLyricsPanel.swift`
 *   (`lyricsBody`, que é literalmente a decisão portada aqui)
 * - `floating-native/Sources/LineaFloating/FloatingNoLyricsView.swift` e
 *   `FloatingNowPlayingLoadingView.swift` (a cópia e a geometria)
 *
 * A MÁQUINA continua em Swift: os 15s de timeout, o auto-retry único e o
 * debounce de 12s do veredito "sem letra" NÃO são reimplementados aqui — o
 * `lyricsPhase` e o `noLyricsCause` chegam prontos pela ponte
 * (`media:player-state`). Reimplementar a máquina em TS reintroduziria a
 * corrida conhecida do "none" atrasado apagando a letra boa da faixa atual.
 *
 * Os números em `lyricsPhase.test.ts` são ABSOLUTOS de propósito: um teste
 * escrito contra a própria constante passa verde com a constante errada.
 */

/**
 * `Models.swift:30`. Os MESMOS nomes que a ponte publica.
 * - `idle`: ainda não há contexto de faixa (nada tocando)
 * - `resolving`: uma faixa está tocando e a letra está sendo buscada
 * - `found`: chegou um documento não vazio (`source != "none"`)
 * - `none`: veredito terminal de "esta faixa não tem letra" (`source == "none"`)
 */
export type LyricsPhase = "idle" | "resolving" | "found" | "none";

/**
 * POR QUE a máquina parou em `none` (`FloatingHostViewModel.NoLyricsCause`).
 *
 * `track` = veredito honesto do backend. `stalled` = nenhum veredito chegou
 * (offline, fetch morto). A regra é explícita no Swift e não é estética: uma
 * falha de rede NUNCA pode ser apresentada como fato sobre a faixa.
 */
export type NoLyricsCause = "track" | "stalled";

/** O que o painel de letra desenha. `lyrics` e `nothing` não são deste componente. */
export type LyricsState =
  | { kind: "lyrics" }
  | { kind: "loading" }
  | { kind: "noLyrics"; cause: NoLyricsCause }
  | { kind: "nothing" };

export type LyricsStateInput = {
  phase: LyricsPhase;
  /** Ausente = `track`, o mesmo default do `@Published noLyricsCause`. */
  cause?: NoLyricsCause;
  lineCount: number;
  /** Há faixa? (`!title.isEmpty` no `noLyricsCollapsed` do view model.) */
  hasTrack: boolean;
};

/**
 * Porte de `FloatingLyricsPanel.lyricsBody`:
 *
 * ```swift
 * if lyricLines.isEmpty {
 *     switch lyricsPhase {
 *     case .resolving: FloatingNowPlayingLoadingView()
 *     case .none:      FloatingNoLyricsView(cause:onRetry:)
 *     case .found, .idle: Color.clear
 *     }
 * } else { lyricsScroller }
 * ```
 *
 * A ordem é a do Swift, e a primeira linha é a que mais pesa: HAVENDO LINHAS,
 * a letra vence a fase. É a defesa contra o `none` atrasado da faixa anterior
 * apagando a letra boa da atual (a família de bugs "Madonna"/"traitor").
 *
 * `hasTrack` não existe no `lyricsBody` porque lá ele é o portão de MONTAGEM
 * (sem faixa o `RootView` nem monta a superfície de reprodução; a fase `idle`
 * é justamente "ainda não há contexto de faixa"). Aqui ele vira uma condição
 * explícita porque a UI web monta um componente só, não uma árvore de telas.
 * `hasTrack: false` com linhas é combinação que a ponte não produz.
 *
 * `found` e `idle` sem linhas caem em `nothing` — `Color.clear`, o "Reading B":
 * o cromo do player fica, só o painel da letra troca.
 */
export function lyricsState(input: LyricsStateInput): LyricsState {
  if (input.lineCount > 0) return { kind: "lyrics" };
  if (!input.hasTrack) return { kind: "nothing" };
  switch (input.phase) {
    case "resolving":
      return { kind: "loading" };
    case "none":
      return { kind: "noLyrics", cause: input.cause ?? "track" };
    default:
      return { kind: "nothing" };
  }
}

/**
 * A cópia de cada causa, VERBATIM de `LineaStrings.Lyrics`
 * (`unavailable`, `didNotLoad`, `checkConnection`).
 *
 * `icon` é o NOME DO SÍMBOLO SF do gêmeo (`FloatingNoLyricsView.swift:37`),
 * escrito aqui como provenance, não como chave de `icons.ts`: aquele arquivo é
 * GERADO por `scripts/generate-icons.mjs` e hoje não tem nenhum dos dois. O
 * Swift registra por que o glifo da faixa NÃO é uma nota musical cortada:
 * aquilo se lê como "sem áudio / mudo", a ideia errada enquanto a música está
 * tocando (revisão do dono, 2026-07-04) — o que também descarta reaproveitar o
 * `lyrics` que já existe em `icons.ts`.
 *
 * `retry` só existe no estol: re-rodar a resolução para uma faixa que o
 * backend já disse não ter letra não conserta nada.
 */
export const NO_LYRICS_COPY = {
  track: {
    icon: "text.badge.xmark",
    title: "Sem letra disponível",
    detail: null,
    retry: false,
  },
  stalled: {
    icon: "wifi.slash",
    title: "A letra não carregou",
    detail: "Verifique sua conexão",
    retry: true,
  },
} as const;

/**
 * `.font(.system(size: 30, weight: .light))` do glifo
 * (`FloatingNoLyricsView.swift:38`). Guardado aqui porque o glifo ainda não é
 * desenhado (falta em `icons.ts`) e o número não pode se perder no caminho.
 */
export const NO_LYRICS_GLYPH_SIZE = 30;

/** `LineaStrings.Search.retry` — a MESMA cápsula de toda falha recuperável. */
export const RETRY_LABEL = "Tentar de novo";

/**
 * As três barras redigidas do `.resolving`
 * (`FloatingNowPlayingLoadingView.placeholderBar`): fatores de largura sobre
 * 500pt e altura 34pt na primeira (`isLead`), 22pt nas outras.
 */
export const LOADING_BARS = [
  { widthFactor: 0.92, height: 34 },
  { widthFactor: 0.78, height: 22 },
  { widthFactor: 0.65, height: 22 },
] as const;

/** `.frame(maxWidth: 500 * width)` — o fator multiplica ISTO, não a janela. */
export const LOADING_BAR_MAX_WIDTH = 500;

/** `VStack(spacing: 24)` entre as barras. */
export const LOADING_BAR_GAP = 24;

/** `LineaDesign.Layout.lyricsColumnMaxWidth` (`DesignSystem.swift:245`). */
export const LOADING_COLUMN_MAX_WIDTH = 972.8;

/** `.padding(.horizontal, 20)` do bloco de carregando. */
export const LOADING_PADDING_X = 20;

/**
 * `LineaMotion.Duration.loadingShimmer` = 1.2s, o período de UM ciclo
 * completo do brilho (ida e volta), não de meia varredura.
 */
export const LOADING_SHIMMER_MS = 1200;

/**
 * `offset(x: phase * 160 - 80)`: o degradê tem a LARGURA DA BARRA e oscila
 * ±80pt em torno do centro. Não é uma faixa estreita correndo a barra inteira
 * — nas pontas do ciclo sobra mesmo uma tira sem brilho, como no nativo.
 */
export const LOADING_SHIMMER_TRAVEL = 80;
