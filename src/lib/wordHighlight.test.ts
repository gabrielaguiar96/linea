// Origem: lyric-overlay-plus 346c2e17:src/lib/wordHighlight.test.ts
import { describe, expect, test } from "bun:test";
import type { LyricLine, WordTimestamp } from "./instrumental";
import { currentWordIndex, WORD_TONE_ALPHAS, WORD_TONE_COLORS, wordJoiner, wordPieces } from "./wordHighlight";

/**
 * Portado de `LyricWordHighlightTests.swift`. Números e strings ABSOLUTOS:
 * comparar um resultado contra a própria constante do módulo passa mesmo com a
 * constante errada.
 */

function sampleLine(id: string): LyricLine {
  return {
    id,
    text: "hello world",
    timestampMs: 0,
    isInstrumental: false,
    words: [
      { text: "hello", startMs: 0, endMs: 500 },
      { text: "world", startMs: 500, endMs: 1000 },
    ],
  };
}

const fourWords: WordTimestamp[] = [
  { text: "aaa", startMs: 0, endMs: 500 },
  { text: "bbb", startMs: 500, endMs: 1000 },
  { text: "ccc", startMs: 1000, endMs: 1500 },
  { text: "ddd", startMs: 1500, endMs: 2000 },
];

describe("currentWordIndex", () => {
  test("escolhe a palavra sob a posição", () => {
    expect(currentWordIndex([sampleLine("a")], "a", 600)).toBe(1);
  });

  test("linha sem tempo por palavra devolve null", () => {
    const lines: LyricLine[] = [{ id: "a", text: "x", timestampMs: 0 }];
    expect(currentWordIndex(lines, "a", 100)).toBeNull();
  });

  test("`words: []` devolve null — é o que chega em toda letra do lrclib", () => {
    // `[]` é truthy: sem o teste de tamanho, a linha entraria no karaokê com
    // zero tokens e renderizaria vazia.
    const lines: LyricLine[] = [{ id: "a", text: "x", timestampMs: 0, words: [] }];
    expect(currentWordIndex(lines, "a", 100)).toBeNull();
  });

  test("id que não existe na lista devolve null", () => {
    expect(currentWordIndex([], "z", 0)).toBeNull();
  });

  test("sem linha atual devolve null", () => {
    expect(currentWordIndex([sampleLine("a")], null, 600)).toBeNull();
  });

  test("intervalo semi-aberto: o início entra, o fim não", () => {
    const lines = [sampleLine("a")];
    expect(currentWordIndex(lines, "a", 0)).toBe(0);
    expect(currentWordIndex(lines, "a", 499)).toBe(0);
    expect(currentWordIndex(lines, "a", 500)).toBe(1);
    expect(currentWordIndex(lines, "a", 999)).toBe(1);
    expect(currentWordIndex(lines, "a", 1000)).toBeNull();
  });
});

describe("wordPieces — cores da varredura", () => {
  test("cantadas e ativa brancas, futuras esmaecidas", () => {
    const pieces = wordPieces(fourWords, 1, "current");
    expect(pieces.map((p) => p.tone)).toEqual(["active", "active", "upcoming", "upcoming"]);
    // A divisão precisa SER visível: o tom esmaecido difere do branco cheio.
    expect(WORD_TONE_COLORS.active).toBe("rgba(255,255,255,1)");
    expect(WORD_TONE_COLORS.upcoming).toBe("rgba(255,255,255,0.62)");
    expect(WORD_TONE_COLORS.upcoming).not.toBe(WORD_TONE_COLORS.active);
  });

  test("os alfas do painel são os das cores", () => {
    for (const tone of ["active", "upcoming"] as const) {
      expect(WORD_TONE_COLORS[tone]).toBe(`rgba(255,255,255,${WORD_TONE_ALPHAS[tone]})`);
    }
  });

  test("a primeira palavra ativa já pinta ela mesma", () => {
    expect(wordPieces(fourWords, 0, "current").map((p) => p.tone)).toEqual([
      "active",
      "upcoming",
      "upcoming",
      "upcoming",
    ]);
  });

  test("índice nulo pinta a linha INTEIRA uniforme", () => {
    // Os primeiros quadros da linha, antes de o relógio de palavra resolver.
    // Esmaecer metade da linha aqui seria mentira.
    expect(wordPieces(fourWords, null, "current").map((p) => p.tone)).toEqual([
      "active",
      "active",
      "active",
      "active",
    ]);
  });

  test("papel não-atual ignora o índice", () => {
    for (const role of ["previous", "next", "inactive"] as const) {
      expect(wordPieces(fourWords, 1, role).map((p) => p.tone)).toEqual([
        "active",
        "active",
        "active",
        "active",
      ]);
    }
  });
});

describe("wordPieces — emenda dos tokens (OVERLAY-11)", () => {
  function plainText(words: string[]): string {
    const timed = words.map((text, index) => ({
      text,
      startMs: index * 500,
      endMs: (index + 1) * 500,
    }));
    return wordPieces(timed, null, "current")
      .map((p) => p.text)
      .join("");
  }

  test("separadas por espaço mantêm o espaço e não sobra um no fim", () => {
    // Um espaço à direita desloca a linha centrada do eixo.
    expect(plainText(["hello", "world"])).toBe("hello world");
  });

  test("CJK emenda sem espaço inventado", () => {
    expect(plainText(["君の", "名前"])).toBe("君の名前");
    expect(plainText(["ひら", "がな"])).toBe("ひらがな");
  });

  test("linha de escrita mista mantém o espaço em cada fronteira", () => {
    expect(plainText(["君の", "名前", "is", "nice"])).toBe("君の名前 is nice");
    expect(plainText(["singing", "夜に", "駆ける"])).toBe("singing 夜に駆ける");
  });

  test("hangul continua separado por espaço", () => {
    expect(plainText(["안녕", "하세요"])).toBe("안녕 하세요");
  });

  test("uma palavra só não ganha emenda", () => {
    expect(plainText(["sozinha"])).toBe("sozinha");
  });

  test("lista vazia devolve lista vazia", () => {
    expect(wordPieces([], 0, "current")).toEqual([]);
  });
});

describe("wordJoiner", () => {
  test("latim com latim é espaço", () => {
    expect(wordJoiner("hello", "world")).toBe(" ");
  });

  test("CJK com CJK é vazio", () => {
    expect(wordJoiner("君の", "名前")).toBe("");
  });

  test("basta um lado não-CJK para o espaço voltar", () => {
    expect(wordJoiner("名前", "is")).toBe(" ");
    expect(wordJoiner("is", "名前")).toBe(" ");
  });

  test("token vazio não emenda em nada", () => {
    expect(wordJoiner("", "名前")).toBe(" ");
    expect(wordJoiner("名前", "")).toBe(" ");
  });

  test("um ideograma do plano suplementar continua sendo CJK", () => {
    // U+20000 tem par surrogate em UTF-16: fatiar por `charCodeAt` leria
    // 0xD840, que cai fora de toda faixa e devolveria espaço.
    expect(wordJoiner("\u{20000}", "\u{20001}")).toBe("");
  });
});
