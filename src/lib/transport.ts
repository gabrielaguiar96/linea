// Origem: lyric-overlay-plus 346c2e17:src/lib/transport.ts
/**
 * As regras puras do transporte: scrubber, volume e o cluster de botões.
 *
 * GÊMEOS EM SWIFT:
 *   `floating-native/Sources/LineaFloating/FloatingPlayerScrubber.swift`
 *   `floating-native/Sources/LineaFloating/FloatingPlayerVolume.swift`
 *   `floating-native/Sources/LineaFloating/FloatingPlayerControls.swift`
 * e o roteamento do arrasto em `LineaFloating.swift` (`linea_control_drag`,
 * `model.onSeek`, `model.onVolume`), que é onde moram as duas políticas que
 * mais pesam aqui: o seek SÓ no soltar e o debounce de 2% do volume.
 *
 * No nativo o arrasto nem passa pelo SwiftUI: o `LineaPanel` (Rust) intercepta
 * o mouse-down sobre os retângulos registrados e conduz o gesto ele mesmo. Num
 * WebView normal essa camada inteira desaparece e os eventos de ponteiro
 * bastam — mas as POLÍTICAS que ela carrega continuam valendo, e é por isso
 * que elas vivem aqui, num módulo puro com teste, e não dentro dos componentes.
 */

import { formatTime } from "./design";
import { t } from "./i18n";

/** `FloatingRepeatMode` (FloatingHostViewModel.swift:11-12). */
export type RepeatMode = "off" | "all" | "one";

// --- Fração ↔ posição -----------------------------------------------------

/** Prende em 0…1. O `max(0, min(1, …))` que aparece em TODO caminho do nativo. */
export function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(1, value));
}

/**
 * Onde o preenchimento do fio deve parar.
 *
 * Sem duração (blob HLS do Apple Music, onde `audio.duration` é a playlist
 * inteira) a fração é 0 — não há progresso conhecido a desenhar.
 */
export function positionFraction(positionMs: number, durationMs: number): number {
  if (durationMs <= 0) return 0;
  return clamp01(positionMs / durationMs);
}

/** The share `fraction` of something `pixels` wide, to the nearest whole pixel; as it is while the width is not known. */
export function wholePixels(fraction: number, pixels: number): number {
  const whole = Math.round(pixels);
  return whole > 0 ? Math.round(fraction * whole) / whole : fraction;
}

/**
 * O alvo do seek em ms. `Int((frac * dur).rounded())` — arredonda, não trunca
 * (`linea_control_drag`, slot 0).
 */
export function fractionToPositionMs(fraction: number, durationMs: number): number {
  if (durationMs <= 0) return 0;
  return Math.round(clamp01(fraction) * durationMs);
}

/**
 * A fração sob o ponteiro, medida sobre o retângulo do TRILHO.
 *
 * Gêmeo de `fraction_in_slot` em `linea_panel.rs:127-136`: `(x − rx) / rw`,
 * linear sobre a largura TOTAL. Nada de recuo pelo raio das pontas — o recuo
 * mapeava a fração 0…1 num percurso mais curto e o polegar saltava para a
 * direita do dedo (dono, 2026-07-14).
 */
export function fractionAtX(clientX: number, left: number, width: number): number {
  return clamp01((clientX - left) / Math.max(1, width));
}

// --- Tempos ---------------------------------------------------------------

/**
 * O rótulo da direita: `"−57:39"`, COM o sinal (o menos tipográfico, U+2212).
 *
 * Quando o provedor não expõe duração, o texto é um travessão em vez de
 * "-0:00" — um restante negativo forjado é pior do que assumir a ignorância
 * (`FloatingPlayerScrubber.swift:152-158`). O piso em zero é o mesmo do Swift:
 * uma posição interpolada além do fim não pode virar tempo negativo.
 */
export function formatRemaining(positionMs: number, durationMs: number): string {
  if (durationMs <= 0) return "—";
  return `−${formatTime(Math.max(0, durationMs - positionMs))}`;
}

// --- Coalescência do arrasto do scrubber ----------------------------------

export type DragPhase = "begin" | "move" | "end" | "cancel";

/** O que um tique do arrasto deve fazer: mover a prévia e/ou mandar o seek. */
export type ScrubStep = {
  /** Fração a PINTAR agora (e a mandar para a letra). `null` = solta a prévia. */
  preview: number | null;
  /** Fração a MANDAR ao player. `null` na esmagadora maioria dos tiques. */
  seek: number | null;
};

/**
 * A regra que o comentário do nativo justifica em uma linha: mandar seek a
 * cada tique de arraste faz o player raspar/acelerar o áudio
 * (`linea_control_drag`, slot 0). Então durante o arrasto (fases began e
 * changed) só a PRÉVIA anda; o comando sai na fase 2, o soltar.
 *
 * `cancel` existe porque o web tem um evento que o nativo não tem
 * (`pointercancel`): ele solta a prévia SEM comandar nada. É o gêmeo do
 * `ControlDragMonitor.clear()` — sem ele um arrasto órfão deixa o polegar
 * pintado num lugar onde a música nunca foi.
 *
 * Um clique seco também passa por aqui: `begin` + `end` no mesmo ponto, que é
 * exatamente o que o `DragGesture(minimumDistance: 0)` do nativo faz.
 */
export function scrubStep(phase: DragPhase, fraction: number): ScrubStep {
  const value = clamp01(fraction);
  switch (phase) {
    case "begin":
    case "move":
      return { preview: value, seek: null };
    case "end":
      return { preview: null, seek: value };
    case "cancel":
      return { preview: null, seek: null };
  }
}

// --- Passos de acessibilidade e leitura em voz -----------------------------

/**
 * Um incremento/decremento do VoiceOver = ±5%.
 *
 * `null` sem duração conhecida: buscar às cegas arrancaria a música para t=0 —
 * a mesma porteira do tocar-na-linha (`FloatingPlayerScrubber.swift:198-203`).
 */
export function adjustedSeekFraction(
  positionMs: number,
  durationMs: number,
  increment: boolean,
): number | null {
  if (durationMs <= 0) return null;
  return clamp01(positionMs / durationMs + (increment ? 0.05 : -0.05));
}

/** `LineaStrings.Player.progressValue` — "1:24 de 3:10" / "1:24 of 3:10" (`of` from i18n). */
export function progressAccessibilityValue(positionMs: number, durationMs: number, of: string): string {
  if (durationMs <= 0) return formatTime(positionMs);
  return `${formatTime(positionMs)} ${of} ${formatTime(durationMs)}`;
}

/**
 * The progress bar's attributes. With a seek it is today's slider (focusable, the arrows step ±5%);
 * without one it only shows (R8): a `progressbar` with its value and nothing to focus or steer.
 */
export function progressAttributes(seekable: boolean, positionMs: number, durationMs: number): Record<string, string | number | boolean> {
  const shown = {
    "aria-label": t("trackProgress"),
    "aria-valuemin": 0,
    "aria-valuemax": 100,
    "aria-valuenow": Math.round(positionFraction(positionMs, durationMs) * 100),
    "aria-valuetext": progressAccessibilityValue(positionMs, durationMs, t("of")),
  };
  return seekable ? { role: "slider", tabindex: 0, "aria-disabled": durationMs <= 0, ...shown } : { role: "progressbar", ...shown };
}

// --- Volume ---------------------------------------------------------------

/** `max(0, min(100, …))` sobre um inteiro. */
export function clampVolumePercent(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(100, Math.round(value)));
}

/** `Int((fraction * 100).rounded())`, preso em 0…100 (`model.onVolume`). */
export function volumeFractionToPercent(fraction: number): number {
  return clampVolumePercent(clamp01(fraction) * 100);
}

/**
 * O debounce de 2% dos envios de volume.
 *
 * O arrasto inunda este seam (no nativo, o painel E o `DragGesture`; aqui, o
 * `pointermove`), então um valor a menos de 2 pontos do último enviado é
 * engolido. As exceções são literais do Swift: 0 e 100 SEMPRE passam, dos dois
 * lados — mudo e máximo não podem ser perdidos pelo arredondamento, e SAIR do
 * mudo tem de chegar mesmo que o passo seja de 1 ponto.
 */
export function shouldSendVolume(nextPercent: number, lastSentPercent: number | null): boolean {
  if (lastSentPercent === null) return true;
  if (nextPercent === 0 || nextPercent === 100) return true;
  if (lastSentPercent === 0 || lastSentPercent === 100) return true;
  return Math.abs(nextPercent - lastSentPercent) >= 2;
}

/**
 * O que a ponta ESQUERDA faz (PLAYER-11): com som, muda para 0 guardando o
 * nível; mudo, devolve o nível guardado (preso em 1…100, para "restaurar" não
 * cair de volta no mudo) ou 50% quando não há nada guardado — o antigo
 * salto-para-0 perdia o nível do usuário no trilho de 4pt.
 */
export function muteTapTargetPercent(volumePercent: number, restorePercent: number | null): number {
  if (volumePercent > 0) return 0;
  if (restorePercent === null) return 50;
  return Math.max(1, Math.min(100, restorePercent));
}

/**
 * O que a ponta DIREITA faz: +10 pontos, preso em 100. O antigo
 * salto-para-100% era risco auditivo — um clique perdido num ícone apagado
 * disparava volume máximo sem confirmação.
 */
export function stepUpTargetPercent(volumePercent: number): number {
  return Math.min(100, Math.max(0, volumePercent) + 10);
}

/** ±5% por incremento do VoiceOver, em fração (`onVolume` espera 0…1). */
export function adjustedVolumeFraction(volumePercent: number, increment: boolean): number {
  return clamp01(clampVolumePercent(volumePercent) / 100 + (increment ? 0.05 : -0.05));
}

/** `accessibilityVolumeValue` — "70%". */
export function volumeAccessibilityValue(volumePercent: number): string {
  return `${clampVolumePercent(volumePercent)}%`;
}

// --- Cluster de transporte ------------------------------------------------

/**
 * As medidas do cluster, em pontos, ANTES da escala.
 *
 * Saem de `LineaDesign.Layout` (DesignSystem.swift:402-422). Moram aqui, e não
 * em `design.ts`, só porque a escala as multiplica em tempo de render — se um
 * dia migrarem para lá, `transportScale` vai junto.
 */
export const TRANSPORT_METRICS = {
  /** `transportGap`. */
  gap: 6,
  /** `shuffleRepeatButtonWidth`. */
  toggleWidth: 40,
  /** `mainTransportButtonWidth` — prev, play e next. */
  mainWidth: 65,
  /** `playIconSize`. */
  playIcon: 32,
  /** `skipIconSize`. */
  skipIcon: 24,
  /** `shuffleRepeatIconSize`. */
  toggleIcon: 18,
  /**
   * A folga que vira ALTURA da caixa clicável (`playIconSize * scale + 18`) e
   * DIÂMETRO do anel do play (`ringSize + 18`). Sem ela a área sensível
   * colapsava no glifo e só um pixel específico registrava o toque — o bug do
   * play/pause que o dono reportou.
   */
  boxPadding: 18,
  /** `skipDisabledOpacity` — a defesa contra o duplo-skip, esmaecida, não sumida. */
  skipDisabledOpacity: 0.4,
} as const;

/**
 * O fator de escala do cluster. O conjunto de referência de cinco botões mede
 * 60 + 65 + 65 + 65 + 60 = 315px; abaixo disso encolhe proporcionalmente, com
 * piso em 0.55, e nunca passa do tamanho de referência.
 *
 * A largura tem de vir de FORA (o pai já mede a janela). Medir a largura do
 * próprio cluster realimentaria: a escala encolhe o cluster, o cluster
 * encolhido encolhe a escala.
 */
export function transportScale(availableWidth: number): number {
  return Math.min(Math.max(availableWidth / 315, 0.55), 1.0);
}

/**
 * A opacidade de repouso de um botão do transporte.
 *
 * O toggle ACESO é excluído do esmaecimento de 0.8: com ele, um botão apagado
 * sob o cursor (0.8 × 1.0) ficava exatamente tão claro quanto um aceso sem
 * cursor (1.0 × 0.8) — o hover imitava o estado ativo (PLAYER-01).
 */
export function restingOpacity(hovered: boolean, isActiveState: boolean): number {
  return hovered || isActiveState ? 1.0 : 0.8;
}

/**
 * O ciclo do repetir que um toque avança: off → tudo → uma → off.
 *
 * Gêmeo literal de `FloatingRepeatMode.next` (FloatingHostViewModel.swift:14-20),
 * que o `cycleRepeat()` (mesma classe, :2037) aplica OTIMISTA no toque: o motor
 * do YT Music não tem método de player-API para repetir, só o clique na barra
 * dele, que cicla nessa ordem. Por isso a UI avança sozinha e o clique segue.
 */
export function nextRepeatMode(mode: RepeatMode): RepeatMode {
  if (mode === "off") return "all";
  if (mode === "all") return "one";
  return "off";
}

/** `repeatAccessibilityValue` — o valor lido do repetir. */
export function repeatAccessibilityValue(mode: RepeatMode): string {
  if (mode === "all") return "tudo";
  if (mode === "one") return "uma faixa";
  return "desativado";
}

/** `shuffleAccessibilityValue` — o valor lido do aleatório. */
export function shuffleAccessibilityValue(isActive: boolean): string {
  return isActive ? "ativado" : "desativado";
}

/**
 * A fração de busca para uma linha da letra tocada.
 *
 * GÊMEO EM SWIFT: `FloatingLyricsPanel.seekFraction` (:541-546).
 *
 * O detalhe que faz a conta ser esta e não a óbvia: tempo de letra e posição do
 * vídeo NÃO estão no mesmo referencial. O painel acende a linha quando
 * `posiçãoDoVídeo >= carimbo + calibração`, ou seja `letra = vídeo − calibração`.
 * Buscar a linha tocada tem de INVERTER isso: o alvo é `carimbo + calibração`.
 * Sem a inversão, um offset não nulo — o caso normal do ajuste por LRCLIB —
 * manda o vídeo para `carimbo` e acende uma linha ANTERIOR: o usuário toca uma
 * linha e outra ativa.
 *
 * `durationMs <= 0` devolve 0 em vez de NaN (o caso do HLS do Apple Music, que
 * não expõe duração). Quem chama deve ADEMAIS suprimir o toque nesse caso, para
 * uma faixa de duração desconhecida não puxar a reprodução para o começo.
 */
export function lyricSeekFraction(
  lineMs: number,
  durationMs: number,
  calibrationOffsetMs = 0,
): number {
  if (durationMs <= 0) return 0;
  return Math.max(0, Math.min(1, (lineMs + calibrationOffsetMs) / durationMs));
}
