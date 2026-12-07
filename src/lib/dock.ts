// Origem: lyric-overlay-plus 346c2e17:src/lib/dock.ts
/**
 * Regras puras do MODO DOCK da tela de reprodução.
 *
 * GÊMEO EM SWIFT: `floating-native/Sources/LineaFloating/PlayingSurfaceView.swift`
 * no ramo `dockBody` (linhas 421-470), mais `PlayingSurfaceGeometry.makeDock`,
 * `DockMetrics.swift` e `DockTransportPolicy.swift`.
 *
 * NÃO é a `PlayingDockView.swift`, apesar de ela ser a mais bem documentada do
 * assunto: aquele arquivo não tem call site em `Sources/` — só o rig de
 * snapshot o instancia — e diverge do vivo em sete valores, incluindo a cor de
 * fundo, a sombra do play e o espaçamento do transporte. Ele também não tem o
 * botão de expandir, que no app existe.
 *
 * Os testes em `dock.test.ts` usam números ABSOLUTOS, nunca as constantes
 * daqui: um teste escrito contra a própria constante passa mesmo com a
 * constante errada, e foi assim que um `700` virou `640` sem nenhum vermelho.
 */

import { HEIGHT_DOCK } from "./design";

/**
 * `LineaDesign.Layout.heightCompactBar` (DesignSystem.swift:494).
 *
 * ATENÇÃO — são DOIS limiares diferentes, e confundi-los é o defeito clássico
 * desta superfície:
 *
 * - **220** (aqui) responde "esta janela É o dock?". `PlayingSurfaceGeometry.make`
 *   e `PlayingFullBleedLayout.resolve` mandam qualquer janela com altura ≤ 220
 *   para o dock, INDEPENDENTE da largura — não existe "1-coluna esmagado".
 * - **80** (`HEIGHT_DOCK`, importado abaixo) é o TETO da faixa de vidro dentro
 *   da janela e o limiar do chip aceso na barra de cromo.
 *
 * O comentário em `PlayingFullBleedLayout.swift:10` diz "heightCompactBar (140)"
 * e está desatualizado; a constante é 220.
 */
export const HEIGHT_COMPACT_BAR = 220;

/** `LineaDesign.Layout.dockDefaultHeight` — fallback quando a Dock do macOS
 * não é mensurável (autohide, ou Dock na lateral, onde não há inset embaixo). */
export const DOCK_DEFAULT_HEIGHT = 70;

/** `PlayingSurfaceGeometry.dockThumbMin` / `dockThumbMax`. */
export const DOCK_THUMB_MIN = 28;
export const DOCK_THUMB_MAX = 56;

/** `PlayingSurfaceGeometry.dockHorizontalPadding`. */
export const DOCK_HORIZONTAL_PADDING = 12;

/** `HStack(spacing: 10)` do `dockBody` — e o mesmo 10 do `lineX = cover.maxX + 10`. */
export const DOCK_ROW_GAP = 10;

/**
 * Reserva NOMINAL do transporte (`transportW` em `makeDock`).
 *
 * Ela NÃO é a largura real do cluster: em repouso ele mede 58 e no hover 138.
 * Serve só para calcular a largura da linha que entra no `lyricsFontSize` — é
 * de propósito que a fonte não muda quando o hover revela os botões (o rótulo
 * é `frame(maxWidth: .infinity).layoutPriority(1)`, ele reflui; a fonte não).
 */
export const DOCK_TRANSPORT_RESERVE = 90;

/** `clipShape(RoundedRectangle(cornerRadius: 8))` da miniatura. */
export const DOCK_COVER_RADIUS = 8;

/** O fio de progresso colado na base. INDICADOR, nunca alvo de clique. */
export const DOCK_WIRE_HEIGHT = 3;

/**
 * `ResizeFrameView.borderThickness`. A faixa de baixo tem de continuar sendo
 * redimensionamento: registrar um slot de scrubber ali sequestrou o resize da
 * borda inferior e transformou o arrasto em seek (log 19:59–20:00, owner
 * 2026-07-29). É por isso que o fio é só visual.
 */
export const DOCK_RESIZE_EDGE = 8;

/**
 * `FloatingLyricLineView.fitMinScale` com `singleLine: true`.
 *
 * O dock mostra a linha INTEIRA: `lineLimit(1)` + `allowsTightening(true)` +
 * `minimumScaleFactor(0.4)` encolhe o tipo até 40% em vez de quebrar em duas
 * (não há altura) ou reticenciar (a linha é o motivo da superfície existir).
 */
export const DOCK_LINE_MIN_SCALE = 0.4;

/** `minimumScaleFactor(0.6)` do fallback de título (PlayingSurfaceView.swift:498). */
export const DOCK_TITLE_MIN_SCALE = 0.6;

/**
 * `scaleEffect(1.03)` do papel `.current` (FloatingLyricLineView.swift:119).
 *
 * Ela entra DUAS vezes: no desenho, e na conta do encaixe. O realce é aplicado
 * DEPOIS do layout, então uma linha que coube exatamente na caixa renderiza 3%
 * mais larga que ela. No SwiftUI isso não corta porque o clip está na borda da
 * barra, a 12pt de distância; na web o clip está colado no rótulo. Por isso a
 * caixa alvo do encaixe é `largura / 1.03`, e não a largura cheia.
 */
export const DOCK_LINE_CURRENT_SCALE = 1.03;

/** `.font(.system(size: 14, weight: .semibold))` do fallback de título. */
export const DOCK_TITLE_FONT_SIZE = 14;

/** `.animation(.easeInOut(duration: 0.16), value: hovering)`, em ms. */
export const DOCK_HOVER_DURATION_MS = 160;

/** `GlassOpacityPreference.defaultPanel` — densidade do vidro, travada 2026-08-02. */
export const DOCK_GLASS_COVER_OPACITY = 0.62;

/**
 * `Color(red: 0.07, green: 0.08, blue: 0.11)` — o `@State panelColor` de
 * `PlayingSurfaceView.swift:36`, o que a barra pinta ANTES de a extração de cor
 * da capa resolver. Declarado aqui e não importado de `QUEUE_PLATE`: é a mesma
 * constante do Swift, mas um token com nome de fila lido no dock engana.
 */
export const DOCK_GLASS_FALLBACK_COLOR = "#12141c";

/** `placeholder: Color.white.opacity(0.06)` do `CoverFillImage`. */
export const DOCK_COVER_PLACEHOLDER = "rgba(255,255,255,0.06)";

/**
 * Caixas do transporte no dock, de `transportCluster(playSize: 34, skipSize: 28,
 * playFont: 13, skipFont: 12, ...)` e do `dockExpandWidth`/`frame(24, 26)`.
 *
 * Os glifos são o `font(size:)` do Swift, a mesma convenção que o 1-coluna já
 * usa na UI web (lá o Swift pede 18/14 e o `Icon` recebe 18/14).
 *
 * As larguras derivadas — que os testes travam — saem do `HStack(spacing: 8)`
 * com QUATRO filhos: os slots colapsam a zero fora do hover, mas os três
 * espaçamentos de 8 permanecem.
 * - repouso: 0 + 8 + 34 + 8 + 0 + 8 + 0 = 58
 * - hover:  28 + 8 + 34 + 8 + 28 + 8 + 24 = 138
 */
export const DOCK_TRANSPORT = {
  play: 34,
  playGlyph: 13,
  skip: 28,
  skipGlyph: 12,
  /** `dockExpandWidth` — a largura do SLOT. */
  expand: 24,
  /** `.frame(width: 24, height: 26)` do glifo de expandir. */
  expandHeight: 26,
  expandGlyph: 12,
  gap: 8,
} as const;

/** Cores do transporte, uma a uma do `dockBody`. */
export const DOCK_TRANSPORT_COLORS = {
  /** `Color(red: 0.09, green: 0.07, blue: 0.06)` — a tinta do play. */
  playGlyph: "#17120f",
  playFill: "rgba(255,255,255,0.94)",
  skip: "rgba(255,255,255,0.92)",
  expand: "rgba(255,255,255,0.82)",
  /** `edgeScrubberVisualWire`: trilho branco @0.22, tocado branco cheio. */
  wireTrack: "rgba(255,255,255,0.22)",
  wirePlayed: "#fff",
} as const;

/**
 * Esta janela é a superfície DOCK?
 *
 * `PlayingSurfaceGeometry.make`: `if h <= heightCompactBar { return makeDock(...) }`.
 * Só a ALTURA decide — 900×150 é dock no app nativo, ainda que `currentPreset`
 * de `design.ts` (que copiou o resolvedor do chip, com 80 e mais um teste de
 * largura) classifique a mesma janela como duas colunas.
 */
export function isDockSurface(height: number, dockLocked = false): boolean {
  // Regra 1.5 do `ResolvedLayout.resolve`: com o dock TRAVADO o dono escolheu o
  // dock, e a altura deixa de decidir. Sem isso um dock alto (uma Dock do macOS
  // grande, ou o meio do morph) era reclassificado como uma coluna — o "dock da
  // web não gruda" que a auditoria descreve.
  if (dockLocked) return true;
  return height <= HEIGHT_COMPACT_BAR;
}

/**
 * Altura da faixa de vidro dentro da janela: `barH = min(size.height, heightDock)`.
 *
 * O teto existe porque o dock pode estar TRAVADO (`dockLocked`) com o frame
 * ainda alto no meio do morph — sem ele a miniatura e a linha esticariam para
 * uma barra de 200pt de altura no meio da animação.
 */
export function dockBarHeight(windowHeight: number): number {
  return Math.min(Math.max(0, windowHeight), HEIGHT_DOCK);
}

/** `thumb = max(28, min(h - 16, 56))`, centrada verticalmente na faixa. */
export function dockThumbSize(barHeight: number): number {
  return Math.max(DOCK_THUMB_MIN, Math.min(barHeight - 16, DOCK_THUMB_MAX));
}

/** `lineX = cover.maxX + 10` — onde a linha de letra começa. */
export function dockLineX(barHeight: number): number {
  return DOCK_HORIZONTAL_PADDING + dockThumbSize(barHeight) + DOCK_ROW_GAP;
}

/**
 * Largura da linha, `max(0, w - lineX - transportW - dockHorizontalPadding)`.
 *
 * É a largura que alimenta o `lyricsFontSize` — não a caixa medida do rótulo.
 * A caixa real flexiona com o hover (a barra menos 58 ou menos 138); a fonte
 * não pode flexionar junto, senão o tipo salta quando o mouse entra.
 */
export function dockLineWidth(width: number, barHeight: number): number {
  return Math.max(
    0,
    width - dockLineX(barHeight) - DOCK_TRANSPORT_RESERVE - DOCK_HORIZONTAL_PADDING,
  );
}

/**
 * O `minimumScaleFactor` do SwiftUI, que a web não tem: quanto encolher o tipo
 * para a linha inteira caber em uma linha só.
 *
 * `available` é a caixa do rótulo e `natural` a largura que o texto ocuparia
 * sem quebra, MEDIDA no tamanho de fonte base. Abaixo do piso o Swift desiste e
 * reticencia — aqui também.
 *
 * As duas medidas chegam do DOM por caminhos DIFERENTES — a sonda por
 * `getBoundingClientRect` num efeito, o rótulo por `bind:clientWidth`, que é um
 * `ResizeObserver` — e no primeiro quadro a segunda ainda pode ser 0. Zero não
 * significa "caixa apertada, encolha ao piso": significa "ainda não medida".
 * Sem esta guarda a linha nasce a 40% e salta para o tamanho certo. Simétrica
 * à de `natural`; nenhuma das duas existe no Swift, onde o layout é síncrono.
 */
export function dockLineFitScale(
  available: number,
  natural: number,
  minScale: number = DOCK_LINE_MIN_SCALE,
): number {
  if (natural <= 0 || available <= 0) return 1;
  return Math.max(minScale, Math.min(1, available / natural));
}

/**
 * Altura da Dock do macOS = a faixa entre o `frame` total e o `visibleFrame` na
 * borda INFERIOR da tela ONDE O PAINEL ESTÁ. `DockMetrics.bottomDockHeight`.
 *
 * Inset ≤ 1 significa que não há Dock embaixo (autohide, ou Dock na lateral) —
 * aí vale o fallback, não zero.
 *
 * NOTA DE FIAÇÃO: nada em Rust nem em JS expõe estes dois retângulos hoje. Sem
 * um comando novo a UI web só consegue usar o fallback de 70.
 */
export function bottomDockHeight(
  frameMinY: number,
  visibleFrameMinY: number,
  fallback: number = DOCK_DEFAULT_HEIGHT,
): number {
  const inset = visibleFrameMinY - frameMinY;
  return inset > 1 ? inset : fallback;
}

/**
 * A altura com que a janela entra no dock: a medida, LIMITADA a 80.
 *
 * Uma Dock grande medindo mais de 80 deixava a janela em ~90pt, que é alto
 * demais para a faixa de vidro e virava 1-coluna na largura do dock — "estado
 * quebrado" (owner 2026-07-19).
 */
export function dockEntryHeight(measuredHeight: number): number {
  return Math.min(measuredHeight, HEIGHT_DOCK);
}

/**
 * `DockTransportPolicy.skipVisible` — anterior/próxima aparecem?
 *
 * No dock são hover-only e COLAPSAM A LARGURA (owner 2026-08-21, 2ª rodada: "o
 * back e next não deveria ocupar espaço das letras por padrão, só no hover").
 * `reserveSkipSlots = true` é o caminho do 1-coluna, onde os slots ficam
 * sempre ocupados para o título não refluir quando o mouse entra.
 */
export function skipVisible(hovering: boolean, reserveSkipSlots: boolean): boolean {
  return reserveSkipSlots || hovering;
}

/**
 * `DockTransportPolicy.expandVisible` — o botão de expandir segue o MESMO
 * regime dos skips. Owner 2026-08-21 (3ª rodada): como overlay ancorado à
 * direita ele ficava ATRÁS do next; agora é irmão sequencial no mesmo HStack e
 * colapsa junto.
 */
export function expandVisible(hovering: boolean, reserveSkipSlots: boolean): boolean {
  return reserveSkipSlots || hovering;
}

/**
 * O destino do botão de EXPANDIR do dock.
 *
 * GÊMEO: `DockExitPolicy.expandTarget` (Swift) e `dock_exit::expand_target`
 * (Rust) — a versão Rust também está sem chamador. As três precisam concordar.
 *
 * `null` = primeira sessão, sem memória → o botão fica OCULTO, porque não há
 * para onde expandir ainda. Chave presente mas vazia ou inválida cai em
 * `oneColumn`: 380×600 é o menor salto visual saindo do dock.
 */
export type TallDestination = "oneColumn" | "twoColumn";

export function expandTarget(lastTallPresetRaw: string | null | undefined): TallDestination | null {
  if (lastTallPresetRaw === null || lastTallPresetRaw === undefined) return null;
  if (lastTallPresetRaw === "") return "oneColumn";
  return lastTallPresetRaw === "twoColumn" ? "twoColumn" : "oneColumn";
}

/**
 * Memorizar este modo como "último modo alto"? O dock NUNCA sobrescreve —
 * entrar nele preserva o destino de volta.
 */
export function shouldRecordTallPreset(modeRaw: string): boolean {
  return modeRaw === "oneColumn" || modeRaw === "twoColumn";
}

/**
 * The bar stays locked only while the window is bar-sized: dragging its edge taller than a bar
 * (`HEIGHT_COMPACT_BAR`) is the owner leaving the bar (linea, PR #4 review).
 */
export function dockLockAfterResize(locked: boolean, height: number): boolean {
  return locked && height <= HEIGHT_COMPACT_BAR;
}
