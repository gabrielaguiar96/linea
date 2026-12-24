// Origem: lyric-overlay-plus 346c2e17:src/lib/instrumental.ts
/**
 * As janelas instrumentais — os trechos sem voz onde as bolinhas entram.
 *
 * GÊMEO EM SWIFT: `floating-native/Sources/LineaFloating/InstrumentalWindows.swift`
 * (a fabricação das linhas) e `InstrumentalDotsView.swift` (o `fillProgress`).
 *
 * O documento de letra JÁ carrega `isInstrumental` (`src-tauri/src/lyrics/types.rs`),
 * mas NENHUMA fonte em Rust liga esse campo: todos os construtores gravam
 * `false` e nenhuma política insere linhas sintéticas. Quem fabrica as janelas
 * é o cliente — hoje só o Swift, e a partir daqui também a UI web. Sem esta
 * camada as bolinhas nunca aparecem, por mais bonita que seja a view.
 *
 * As linhas fabricadas entram NA MESMA lista da letra, com `text: ""` e um id
 * prefixado, porque é assim que elas participam da linha ativa, do papel
 * (current/previous/next) e da rolagem sem nenhum caminho paralelo.
 */

/** `FloatingWordTimestamp` / `WordTimestamp` em `timestamp_types.rs`. */
export type WordTimestamp = {
  text: string;
  startMs: number;
  endMs: number;
};

/**
 * Uma linha do documento. `timestampMs` some do JSON numa linha sem tempo
 * (`skip_serializing_if`), e `words` chega SEMPRE — como `[]` quando não há
 * tempo por palavra, nunca ausente (o campo não tem `skip_serializing_if`).
 * Um `if (line.words)` seria verdadeiro para `[]`; teste sempre o tamanho.
 */
export type LyricLine = {
  id: string;
  text: string;
  timestampMs?: number | null;
  isInstrumental?: boolean;
  words?: WordTimestamp[];
};

/**
 * Silêncio REAL mínimo (fim do canto → próximo vocal) para as bolinhas
 * entrarem. Medido no silêncio, NÃO no vão começo-a-começo: aquele contava o
 * tempo cantado da própria linha, e uma pausa curta depois de uma linha rápida
 * qualificava (dono ao vivo 2026-07-18: "aparecendo em pausas curtas").
 *
 * No Swift o valor é sobrescrito em tempo de execução por
 * `LINEA_INSTRUMENTAL_THRESHOLD_MS`, para o dono afinar ao vivo sem recompilar.
 * A web não lê ambiente, então o limiar é PARÂMETRO — e é PARÂMETRO VAZIO por
 * enquanto: NENHUM código em `src-tauri/` lê essa variável (só
 * `InstrumentalWindows.swift` lê), então não há de onde tirar o valor e a web
 * fica neste default. Enquanto o Rust não expuser o número, afinar ao vivo pelo
 * ambiente vale para o painel nativo e NÃO vale para a UI web.
 */
export const DEFAULT_INSTRUMENTAL_THRESHOLD_MS = 9000;

/** Piso de permanência de uma linha só-texto: o mínimo antes de as bolinhas
 * tomarem a tela (linhas curtas, "Yeah", "in"). Linha com tempo por palavra
 * usa o fim da última palavra e ignora este piso. */
export const INSTRUMENTAL_HOLD_DWELL_MS = 2000;

/** Ritmo de canto estimado por token separado por espaço. Baladesco de
 * propósito: subestimar cobre o cantor, que é o defeito relatado. */
export const INSTRUMENTAL_MS_PER_WORD = 450;

/** Teto da estimativa, para um paredão de texto não engolir um instrumental
 * de verdade. */
export const INSTRUMENTAL_MAX_LINE_HOLD_MS = 12000;

/** Prefixo do id das linhas fabricadas — é por ele que a fiação sabe que a
 * linha não veio do provedor. */
export const INSTRUMENTAL_ID_PREFIX = "__instr__";

/** `LineaDesign.Layout.instrumentalDotSize`. */
export const INSTRUMENTAL_DOT_SIZE = 10;

/** `LineaDesign.Layout.instrumentalDotGap`. */
export const INSTRUMENTAL_DOT_GAP = 5;

/** `InstrumentalDotsView.rowWidth`: `3 * dotSize + 2 * gap` = 40. Derivado, e
 * não 40 escrito à mão, para mexer na bolinha não desencontrar a máscara. */
export const INSTRUMENTAL_ROW_WIDTH = 3 * INSTRUMENTAL_DOT_SIZE + 2 * INSTRUMENTAL_DOT_GAP;

/**
 * As bolinhas na LETRA (a fileira entre duas linhas, `LyricLines`): maiores e mais espaçadas que as da
 * barra, como no desenho aprovado (lote 2, quadro "instrumental": 13 px de diâmetro e 27 de centro a
 * centro). A barra fica nos números do Swift (`INSTRUMENTAL_DOT_SIZE`, `INSTRUMENTAL_DOT_GAP`). A mesma
 * varredura nos dois tamanhos. `track`: a bolinha ainda não cheia é, no desenho, um disco de branco 35%
 * (miolo 115 sobre o fundo 41 do quadro), não o anel vazio da barra.
 */
export const INSTRUMENTAL_LYRIC_DOTS = { size: 13, gap: 14, track: 0.35 } as const;

/** The dots on their way from the lyrics' (`bar` 0) to the bar's (1), which has them in the middle of a line of
 *  `barLinePx`: their size, their gap and how far under the line's top they are, as drawn, whatever the type grows by on
 *  the way. The lyrics and the bar both draw them by it, so there is one row all the way. */
export function dotsBetween(bar: number, barLinePx: number): { size: number; gap: number; down: number } {
  const share = Math.min(1, Math.max(0, bar));
  const between = (lyrics: number, own: number) => lyrics + (own - lyrics) * share;
  return { size: between(INSTRUMENTAL_LYRIC_DOTS.size, INSTRUMENTAL_DOT_SIZE), gap: between(INSTRUMENTAL_LYRIC_DOTS.gap, INSTRUMENTAL_DOT_GAP), down: between(0, (barLinePx - INSTRUMENTAL_DOT_SIZE) / 2) };
}

/** A largura de uma fileira de três bolinhas: `3 * size + 2 * gap`. */
export function instrumentalRowWidth(size: number, gap: number): number {
  return 3 * size + 2 * gap;
}

/**
 * `InstrumentalDotsView.smoothing` (0.5s). Ponte LINEAR entre os tiques do
 * relógio: a posição não chega a 60 Hz (o Swift publica a ≤10 Hz; na web o
 * piso é um intervalo de 500ms quando a janela está oculta, porque rAF não
 * roda ali). Sem a ponte a varredura anda aos degraus.
 */
export const INSTRUMENTAL_SMOOTHING_MS = 500;

type DisplayLinesOptions = {
  synced: boolean;
  approximateTiming: boolean;
  durationMs: number;
  thresholdMs?: number;
};

/**
 * Quanto uma linha DESTA música costuma ficar na tela: a MEDIANA dos vãos
 * entre linhas consecutivas, ignorando os que já são instrumentais (≥ limiar)
 * — esses não medem canto.
 *
 * Existe porque um `msPerWord` fixo é um chute que erra por música: em faixa
 * lenta, ou numa nota sustentada ("Ooooh"), a linha ainda está sendo cantada
 * quando as bolinhas entram (dono ao vivo, 2026-09-05). `null` quando não há
 * vãos normais suficientes para uma mediana honesta.
 */
export function measuredPaceMs(lines: readonly LyricLine[], thresholdMs: number): number | null {
  const gaps: number[] = [];
  for (let i = 0; i + 1 < lines.length; i += 1) {
    const a = lines[i].timestampMs;
    const b = lines[i + 1].timestampMs;
    if (a === null || a === undefined || b === null || b === undefined) continue;
    const gap = b - a;
    if (gap > 0 && gap < thresholdMs) gaps.push(gap);
  }
  if (gaps.length < 4) return null;
  // `sort()` sem comparador ordena como TEXTO: [4000, 12000] viraria
  // [12000, 4000] e a "mediana" seria ficção.
  gaps.sort((x, y) => x - y);
  return gaps[Math.floor(gaps.length / 2)];
}

/**
 * Estimativa do fim do canto numa linha só-texto: `max(piso, palavras × 450)`,
 * com teto. A intenção do desenho é "nunca mostrar bolinhas sobre uma linha
 * ainda sendo cantada"; um piso fixo de 2s violava isso em linhas longas do
 * lrclib. O ritmo medido da faixa é PISO, não teto: uma linha prolixa que
 * estima mais continua mandando.
 */
export function estimatedSungHoldMs(text: string, pace?: number | null): number {
  const words = text.split(/\s+/).filter((word) => word.length > 0);
  const byWords = words.length * INSTRUMENTAL_MS_PER_WORD;
  const floorMs = Math.max(INSTRUMENTAL_HOLD_DWELL_MS, pace ?? 0);
  return Math.min(Math.max(floorMs, byWords), INSTRUMENTAL_MAX_LINE_HOLD_MS);
}

/**
 * Onde as bolinhas começam: o fim da ÚLTIMA palavra da linha anterior (exato)
 * quando ela tem tempo por palavra, senão `thisTs + permanência estimada`.
 * Sempre abaixo de `nextTs`.
 */
function spanStartMs(line: LyricLine, thisTs: number, nextTs: number, pace: number | null): number {
  const words = line.words;
  if (words !== undefined && words.length > 0) {
    const end = words[words.length - 1].endMs;
    if (end > thisTs && end < nextTs) return end;
  }
  return Math.min(thisTs + estimatedSungHoldMs(line.text, pace), nextTs - 1);
}

function instrumentalLine(startMs: number, tag: string): LyricLine {
  return {
    id: `${INSTRUMENTAL_ID_PREFIX}${tag}-${startMs}`,
    text: "",
    timestampMs: startMs,
    isInstrumental: true,
  };
}

/**
 * A letra COM as linhas instrumentais inseridas (intro, quebras e outro).
 *
 * PORTEIRA: só documento genuinamente sincronizado. O caminho de tempo
 * fabricado (`prepare_lyric_lines` com espaçamento uniforme) devolve
 * `synced == true` com `approximateTiming == true`; a passada uniforme dele
 * fabricaria uma janela entre TODAS as linhas.
 */
export function instrumentalDisplayLines(
  lines: readonly LyricLine[],
  { synced, approximateTiming, durationMs, thresholdMs }: DisplayLinesOptions,
): LyricLine[] {
  if (!synced || approximateTiming || lines.length === 0) return [...lines];
  const threshold = thresholdMs ?? DEFAULT_INSTRUMENTAL_THRESHOLD_MS;
  // Ritmo medido NESTA música, não um número fixo — ver `measuredPaceMs`.
  const pace = measuredPaceMs(lines, threshold);

  const out: LyricLine[] = [];

  // INTRO — instrumental de t=0 até a primeira linha; qualifica pelo próprio vão.
  const firstTs = lines[0].timestampMs;
  if (firstTs !== null && firstTs !== undefined && firstTs >= threshold) {
    out.push(instrumentalLine(0, "intro"));
  }

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    out.push(line);
    if (i + 1 >= lines.length) continue;
    const thisTs = line.timestampMs;
    const nextTs = lines[i + 1].timestampMs;
    if (thisTs === null || thisTs === undefined) continue;
    if (nextTs === null || nextTs === undefined) continue;
    // QUEBRA — mede o silêncio REAL (`nextTs - start`): silêncio de verdade
    // quando a linha tem tempo por palavra, o vão menos a leitura quando é
    // só-texto. NUNCA o vão cru começo-a-começo.
    const start = spanStartMs(line, thisTs, nextTs, pace);
    if (nextTs - start >= threshold) out.push(instrumentalLine(start, `break-${i}`));
  }

  // OUTRO — depois da última linha, medido contra o que resta da faixa.
  const last = lines[lines.length - 1];
  const lastTs = last.timestampMs;
  if (lastTs !== null && lastTs !== undefined && durationMs > 0) {
    const start = spanStartMs(last, lastTs, durationMs, pace);
    if (durationMs - start >= threshold) out.push(instrumentalLine(start, "outro"));
  }
  return out;
}

/**
 * O fim do vão de uma fileira de bolinhas: o `timestampMs` da PRÓXIMA linha.
 * `null` na última (o outro) — sem alvo, as bolinhas ficam estáticas.
 *
 * IMPORTANTE: `lines` é a lista JÁ AUMENTADA (a saída de
 * `instrumentalDisplayLines`). Calcular sobre a lista crua aponta para a linha
 * errada, porque os índices deslocam.
 */
export function instrumentalEndsAtMs(lines: readonly LyricLine[], index: number): number | null {
  const line = lines[index];
  if (line === undefined || line.isInstrumental !== true) return null;
  const next = lines[index + 1];
  if (next === undefined) return null;
  return next.timestampMs ?? null;
}

/**
 * Avanço 0→1 ao longo do vão instrumental. 0 antes do vão (ou sem alvo); 1 no
 * próximo vocal ou depois dele.
 *
 * A varredura é ÚNICA e contínua sobre a fileira inteira de 40pt: em 0.5 a
 * máscara tem 20px, o que deixa a segunda bolinha PELA METADE. Encher bolinha
 * por bolinha é outro desenho — o que o dono recusou em 2026-07-18.
 */
export function instrumentalFillProgress(
  positionMs: number,
  startMs: number,
  endsAtMs: number | null | undefined,
): number {
  if (endsAtMs === null || endsAtMs === undefined || endsAtMs <= startMs) return 0;
  return Math.max(0, Math.min(1, (positionMs - startMs) / (endsAtMs - startMs)));
}
