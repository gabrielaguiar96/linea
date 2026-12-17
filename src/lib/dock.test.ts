// Origem: lyric-overlay-plus 346c2e17:src/lib/dock.test.ts
import { describe, expect, test } from "bun:test";
import {
  bottomDockHeight,
  DOCK,
  DOCK_DEFAULT_HEIGHT,
  DOCK_RESIZE_EDGE,
  dockBarHeight,
  dockEntryHeight,
  dockProgressRect,
  expandTarget,
  HEIGHT_COMPACT_BAR,
  isDockSurface,
  dockCenter,
  nextLyricLine,
  shouldRecordTallPreset,
} from "./dock";

/**
 * Os números aqui são ABSOLUTOS, nunca expressos em termos das constantes de `dock.ts`. Um teste escrito
 * contra a própria constante passa mesmo com a constante errada, e foi exatamente assim que um `700`
 * portado como `640` passou verde na fase 1. Cobrem a geometria da janela da barra (`isDockSurface`,
 * `dockBarHeight`, a saída do dock) e os valores da barra nova (`DOCK`, o progresso, a próxima linha).
 */

describe("os valores portados", () => {
  test("geometria da barra", () => {
    expect(HEIGHT_COMPACT_BAR).toBe(220); // DesignSystem.swift:494
    expect(DOCK_DEFAULT_HEIGHT).toBe(70); // DesignSystem.swift:497
    expect(DOCK_RESIZE_EDGE).toBe(8); // ResizeFrameView.borderThickness
  });
});

describe("isDockSurface", () => {
  test("a fronteira é 220 INCLUSIVE — 221 já é janela alta", () => {
    expect(isDockSurface(220)).toBe(true);
    expect(isDockSurface(221)).toBe(false);
  });

  test("o preset do dock e a Dock medida caem dentro", () => {
    expect(isDockSurface(56)).toBe(true);
    expect(isDockSurface(70)).toBe(true);
    expect(isDockSurface(80)).toBe(true);
  });

  test("só a ALTURA decide: uma janela larga e baixa continua sendo dock", () => {
    // 900×150 é dock no app nativo. O `currentPreset` de `design.ts` copiou o
    // outro resolvedor (altura < 80 E largura < 700) e diria "duas colunas" —
    // por isso a tela não pode ser ligada por aquele.
    expect(isDockSurface(150)).toBe(true);
  });
});

describe("dockBarHeight", () => {
  test("abaixo do teto a faixa é a própria janela", () => {
    expect(dockBarHeight(56)).toBe(56);
    expect(dockBarHeight(70)).toBe(70);
    expect(dockBarHeight(80)).toBe(80);
  });

  test("acima de 80 a faixa de vidro trava — é o caso do dock travado no meio do morph", () => {
    expect(dockBarHeight(81)).toBe(80);
    expect(dockBarHeight(200)).toBe(80);
    expect(dockBarHeight(220)).toBe(80);
  });

  test("altura negativa (janela ainda não medida) não vira faixa negativa", () => {
    expect(dockBarHeight(-10)).toBe(0);
  });
});

describe("bottomDockHeight", () => {
  test("a faixa entre o frame e o visibleFrame é a altura da Dock", () => {
    expect(bottomDockHeight(0, 93)).toBe(93);
    // Tela secundária (origem negativa): é a diferença que conta, não o sinal.
    expect(bottomDockHeight(-1080, -1006)).toBe(74);
  });

  test("sem Dock embaixo (autohide, ou Dock na lateral) vale o fallback 70, não zero", () => {
    expect(bottomDockHeight(0, 0)).toBe(70);
    expect(bottomDockHeight(0, 0.5)).toBe(70);
    // 1 exato NÃO passa: a guarda é `inset > 1`.
    expect(bottomDockHeight(0, 1)).toBe(70);
    expect(bottomDockHeight(0, 1.5)).toBe(1.5);
  });
});

describe("dockEntryHeight", () => {
  test("uma Dock grande é limitada a 80 — acima disso a janela virava 1-coluna esmagado", () => {
    expect(dockEntryHeight(93)).toBe(80);
    expect(dockEntryHeight(120)).toBe(80);
  });

  test("uma Dock pequena entra com a altura medida", () => {
    expect(dockEntryHeight(70)).toBe(70);
    expect(dockEntryHeight(56)).toBe(56);
  });
});

describe("saída do dock", () => {
  test("sem memória o botão de expandir não tem destino — e some", () => {
    expect(expandTarget(null)).toBeNull();
    expect(expandTarget(undefined)).toBeNull();
  });

  test("memória vazia ou inválida cai em uma coluna, o menor salto", () => {
    expect(expandTarget("")).toBe("oneColumn");
    expect(expandTarget("lixo")).toBe("oneColumn");
    expect(expandTarget("dock")).toBe("oneColumn");
  });

  test("duas colunas é lembrado", () => {
    expect(expandTarget("twoColumn")).toBe("twoColumn");
    expect(expandTarget("oneColumn")).toBe("oneColumn");
  });

  test("o dock não sobrescreve a memória", () => {
    expect(shouldRecordTallPreset("dock")).toBe(false);
    expect(shouldRecordTallPreset("oneColumn")).toBe(true);
    expect(shouldRecordTallPreset("twoColumn")).toBe(true);
  });
});

describe("dock travado", () => {
  test("com o dock travado a altura deixa de decidir", () => {
    // 600 está muito acima do limiar de faixa compacta (220) e ainda assim é dock.
    expect(isDockSurface(600, true)).toBe(true);
    expect(isDockSurface(HEIGHT_COMPACT_BAR + 1, true)).toBe(true);
  });

  test("destravado, é a altura como antes", () => {
    expect(isDockSurface(HEIGHT_COMPACT_BAR + 1, false)).toBe(false);
    expect(isDockSurface(HEIGHT_COMPACT_BAR, false)).toBe(true);
    // Sem o argumento, o comportamento antigo — nenhum chamador quebra.
    expect(isDockSurface(56)).toBe(true);
    expect(isDockSurface(600)).toBe(false);
  });
});

describe("the bar", () => {
  test("the_bar_values", () => {
    expect(DOCK).toEqual({ cover: 46, coverRadius: 8, linePx: 17, lineWeight: 750, nextPx: 13, nextAlpha: 0.5, progress: 2, progressInset: 7, padX: 11, gap: 12 });
  });

  test("the_progress_runs_inside_the_bar", () => {
    // From after the cover (11 + 46 + 12) to 12 before the transport, 7 above the bottom edge, never
    // touching the corners.
    expect(dockProgressRect(420, 70, 300)).toEqual({ x: 69, width: 219, y: 61, height: 2 });
  });
});

describe("the next line", () => {
  const line = (id: string, text: string, isInstrumental = false) => ({ id, text, timestampMs: 0, isInstrumental });

  test("the_next_line_skips_instrumental_rows_and_ends_with_the_lyrics", () => {
    const lines = [line("a", "one"), line("b", "", true), line("c", "two")];
    expect(nextLyricLine(lines, 0)).toBe("two");
    expect(nextLyricLine(lines, 2)).toBeNull();
    expect(nextLyricLine(lines, -1)).toBeNull();
  });
});

describe("what the line slot shows", () => {
  test("an_empty_title_with_a_track_is_still_a_track", () => {
    expect(dockCenter({ hasTrack: true, title: "", currentLine: null })).toBe("title");
    expect(dockCenter({ hasTrack: true, title: "", currentLine: "a line" })).toBe("line");
    expect(dockCenter({ hasTrack: false, title: "", currentLine: null })).toBe("idle");
    expect(dockCenter({ hasTrack: false, title: "Gravity", currentLine: "a line" })).toBe("idle");
  });
});
