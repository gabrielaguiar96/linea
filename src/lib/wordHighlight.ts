// Origem: lyric-overlay-plus 346c2e17:src/lib/wordHighlight.ts
/**
 * O realce por palavra — a varredura de karaokê dentro da linha atual.
 *
 * GÊMEO EM SWIFT: `floating-native/Sources/LineaFloating/LyricWordHighlight.swift`
 * (o índice da palavra ativa) e `FloatingLyricLineView.buildAttributedLine` +
 * `joiner` (as cores e a emenda dos tokens).
 *
 * Lógica ÚNICA, como no nativo: o painel de letra (multi-linha) e o dock
 * (recorte de uma linha) leem daqui, para o realce nunca divergir entre os dois.
 */

import type { LyricRole } from "./design";
import type { LyricLine, WordTimestamp } from "./instrumental";

/**
 * Cores da varredura. As palavras JÁ CANTADAS e a ativa ficam brancas cheias
 * (`LineaDesign.Text.active`); as que vêm depois ficam brancas esmaecidas
 * (`Text.wordUpcoming`, white @0.62) — o mesmo passo de dim da linha seguinte.
 */
export const WORD_TONE_COLORS = {
  active: "rgba(255,255,255,1)",
  upcoming: "rgba(255,255,255,0.62)",
} as const;

/**
 * Os mesmos tons como alfa do branco: o painel de letra multiplica pelo alfa da linha (`--dim`), que
 * esmaece a linha pela cor e não pela opacidade, para a sombra da coluna ficar inteira.
 */
export const WORD_TONE_ALPHAS = { active: 1, upcoming: 0.62 } as const satisfies Record<keyof typeof WORD_TONE_COLORS, number>;

export type WordTone = keyof typeof WORD_TONE_COLORS;

/** Um token pronto para virar um `<span>`: o texto JÁ COM a emenda. */
export type WordPiece = {
  text: string;
  tone: WordTone;
};

/**
 * Índice da palavra ativa dentro da linha atual, ou `null`.
 *
 * Intervalo SEMI-ABERTO `[startMs, endMs)`: o início entra, o fim não — é o
 * que faz a virada de palavra acontecer uma vez só, sem duas ativas no mesmo
 * milissegundo.
 *
 * `words` chega SEMPRE do Rust, como `[]` quando não há tempo por palavra
 * (o campo não tem `skip_serializing_if`). E `[]` é TRUTHY em JS: sem o teste
 * de tamanho, toda letra do lrclib entraria no caminho de karaokê com zero
 * palavras e a linha renderizaria VAZIA.
 */
export function currentWordIndex(
  lines: readonly LyricLine[],
  lineId: string | null | undefined,
  interpolatedPositionMs: number,
): number | null {
  if (lineId === null || lineId === undefined) return null;
  const line = lines.find((candidate) => candidate.id === lineId);
  const words = line?.words;
  if (words === undefined || words.length === 0) return null;
  const index = words.findIndex(
    (word) => word.startMs <= interpolatedPositionMs && interpolatedPositionMs < word.endMs,
  );
  return index < 0 ? null : index;
}

/**
 * Scalars de escritas sem espaço entre palavras: Han (unificado + extensões +
 * compatibilidade), Hiragana, Katakana, símbolos e pontuação CJK, e as formas
 * de largura inteira/meia. Hangul NÃO entra de propósito: coreano é separado
 * por espaços.
 */
function isCjkNoSpace(code: number): boolean {
  return (
    (code >= 0x2e80 && code <= 0x303f) || // radicais CJK, Kangxi, símbolos e pontuação
    (code >= 0x3040 && code <= 0x30ff) || // Hiragana + Katakana
    (code >= 0x31f0 && code <= 0x31ff) || // extensões fonéticas do Katakana
    (code >= 0x3400 && code <= 0x4dbf) || // ideogramas unificados, extensão A
    (code >= 0x4e00 && code <= 0x9fff) || // ideogramas unificados
    (code >= 0xf900 && code <= 0xfaff) || // ideogramas de compatibilidade
    (code >= 0xff00 && code <= 0xff9f) || // largura inteira + katakana de meia largura
    (code >= 0x20000 && code <= 0x2fa1f) // extensões B–F + suplemento de compatibilidade
  );
}

/**
 * A emenda de UMA fronteira entre dois tokens (OVERLAY-11).
 *
 * Provedores com tempo por caractere/sílaba (TTML japonês/chinês) tokenizam um
 * texto que NÃO tem espaço nenhum na origem, então um `palavra + " "` cego
 * renderiza "君 の 名 前". Regra: só emenda vazia quando OS DOIS lados da
 * fronteira são CJK sem espaço — uma linha de escrita mista ("君の名前 is
 * nice") mantém os espaços em cada troca de escrita.
 */
export function wordJoiner(left: string, right: string): string {
  const leftCode = [...left].pop()?.codePointAt(0);
  const rightCode = [...right][0]?.codePointAt(0);
  if (leftCode === undefined || rightCode === undefined) return " ";
  return isCjkNoSpace(leftCode) && isCjkNoSpace(rightCode) ? "" : " ";
}

/**
 * Os tokens da linha, já emendados e já com o tom de cada um.
 *
 * Três estados, não dois:
 *  - papel `current` COM índice → `i <= atual` fica ativo, o resto `upcoming`;
 *  - papel `current` SEM índice (os primeiros quadros da linha, antes de o
 *    relógio de palavra resolver) → tom uniforme, NUNCA meia linha esmaecida;
 *  - qualquer outro papel → tom uniforme (linha não-atual não carrega tempo
 *    por palavra; a guarda é explícita).
 *
 * O tom uniforme é o ativo porque, no contrato de camada única (A11YCOPY-03),
 * TODO papel pinta branco puro — o esmaecimento por papel é a opacidade da
 * LINHA, aplicada por quem desenha o parágrafo, e é a única camada de dim.
 *
 * A emenda vai DENTRO do token, como no `word.text + suffix` do Swift: solta
 * entre `<span>`s, o HTML colapsaria (ou duplicaria) o espaço.
 *
 * A varredura é marcada por COR, e só por cor. Nada de peso, `letter-spacing`
 * ou transformação por palavra: qualquer coisa que mude a largura de avanço
 * remede a linha e faz as palavras PULAREM de fileira conforme são cantadas.
 */
export function wordPieces(
  words: readonly WordTimestamp[],
  activeIndex: number | null,
  role: LyricRole,
): WordPiece[] {
  return words.map((word, index) => {
    const suffix = index === words.length - 1 ? "" : wordJoiner(word.text, words[index + 1].text);
    const tone: WordTone =
      role === "current" && activeIndex !== null
        ? index <= activeIndex
          ? "active"
          : "upcoming"
        : "active";
    return { text: word.text + suffix, tone };
  });
}
