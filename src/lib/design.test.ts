// Origem: lyric-overlay-plus 346c2e17:src/lib/design.test.ts
import { describe, expect, test } from "bun:test";
import {
  currentPreset,
  DEFAULT_LYRIC_TEXT_SCALE,
  formatTime,
  lineRole,
  showsBodyToggle,
  WINDOW_PRESETS,
} from "./design";

/**
 * Os números aqui são ABSOLUTOS, nunca expressos em termos das constantes do
 * módulo. Um teste escrito contra a própria constante passa mesmo com a
 * constante errada — foi o que deixou um `700` virar `640` sem nenhum vermelho.
 * Os valores de referência saem de `LineaDesign.Layout` (Swift).
 */
describe("escala da letra", () => {
  test("o default é 1", () => {
    // O redesenho mede a letra por `lyricFontPx` (`look.ts`), relativa a 1: a escala padrão é `medium`.
    expect(DEFAULT_LYRIC_TEXT_SCALE).toBe(1);
  });
});

describe("lineRole", () => {
  test("tudo antes da atual é previous e tudo depois é next", () => {
    // A regra que se perde ao portar: linhas distantes NÃO caem em `inactive`.
    expect(lineRole(0, 5, true)).toBe("previous");
    expect(lineRole(4, 5, true)).toBe("previous");
    expect(lineRole(5, 5, true)).toBe("current");
    expect(lineRole(6, 5, true)).toBe("next");
    expect(lineRole(99, 5, true)).toBe("next");
  });

  test("sem linha atual: sincronizada esmaece tudo, não-sincronizada não", () => {
    expect(lineRole(3, null, true)).toBe("inactive");
    expect(lineRole(3, null, false)).toBe("next");
  });
});

describe("currentPreset", () => {
  test("a altura decide o dock antes da largura", () => {
    // 820 de largura é o preset de 2 colunas, mas achatado vira dock.
    expect(currentPreset(820, 56)).toBe("dock");
    expect(currentPreset(380, 80)).toBe("dock");
  });

  test("acima do dock, a largura escolhe entre uma e duas colunas", () => {
    expect(currentPreset(380, 600)).toBe("oneColumn");
    expect(currentPreset(699, 600)).toBe("oneColumn");
    expect(currentPreset(700, 600)).toBe("twoColumn");
    expect(currentPreset(820, 560)).toBe("twoColumn");
  });

  test("cada preset se reconhece no próprio tamanho", () => {
    for (const name of Object.keys(WINDOW_PRESETS) as (keyof typeof WINDOW_PRESETS)[]) {
      const size = WINDOW_PRESETS[name];
      expect(currentPreset(size.width, size.height)).toBe(name);
    }
  });
});

describe("showsBodyToggle", () => {
  test("não há o que alternar fora do modo player", () => {
    expect(showsBodyToggle("oneColumn", "lyrics", false)).toBe(false);
  });

  test("nem no dock, que não tem espaço para os dois corpos", () => {
    expect(showsBodyToggle("dock", "lyrics", true)).toBe(false);
  });

  test("aparece no player fora do dock, com letra ou fila", () => {
    expect(showsBodyToggle("oneColumn", "lyrics", true)).toBe(true);
    expect(showsBodyToggle("twoColumn", "queue", true)).toBe(true);
    expect(showsBodyToggle("oneColumn", "other", true)).toBe(false);
  });
});

describe("formatTime", () => {
  test("minutos sem zero à esquerda, segundos com dois dígitos", () => {
    expect(formatTime(20_000)).toBe("0:20");
    expect(formatTime(323_000)).toBe("5:23");
    expect(formatTime(0)).toBe("0:00");
    expect(formatTime(60_000)).toBe("1:00");
  });

  test("trunca, não arredonda: 1999ms ainda é o segundo 1", () => {
    expect(formatTime(1_999)).toBe("0:01");
  });

  test("negativo (relógios fora de sincronia) vira zero", () => {
    expect(formatTime(-5_000)).toBe("0:00");
  });

  test("acima de uma hora conta os minutos, sem campo de hora", () => {
    expect(formatTime(3_723_000)).toBe("62:03");
  });
});
