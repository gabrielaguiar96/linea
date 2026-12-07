// Origem: lyric-overlay-plus 346c2e17:src/lib/twoColumn.test.ts
import { describe, expect, test } from "bun:test";
import {
  columnSplit,
  coverWidth,
  liveTwoColumnProgress,
  lyricsRect,
  panelWidth,
  preferredPanelWidth,
  searchOwnsColumn,
  smoothstep,
  snappedTallSurface,
  twoColumnProgress,
} from "./twoColumn";

/**
 * Os números aqui são ABSOLUTOS, nunca escritos em termos das constantes do
 * módulo. Um caso escrito como `expect(twoColumnProgress(MIN)).toBe(0)` é
 * auto-consistente com qualquer valor errado — foi assim que um 700 virou 640
 * sem nenhum vermelho. A referência é `PlayingSurfaceGeometry.swift` e
 * `DesignSystem.swift:486`.
 */

describe("smoothstep", () => {
  test("satura fora de [0,1] e é simétrico no meio", () => {
    expect(smoothstep(-1)).toBe(0);
    expect(smoothstep(0)).toBe(0);
    expect(smoothstep(0.5)).toBe(0.5);
    expect(smoothstep(1)).toBe(1);
    expect(smoothstep(2)).toBe(1);
  });

  test("é suave nas pontas: perto de 0 anda menos que linear", () => {
    expect(smoothstep(0.1)).toBeCloseTo(0.028, 6);
    expect(smoothstep(0.9)).toBeCloseTo(0.972, 6);
  });
});

describe("twoColumnProgress", () => {
  test("as fronteiras do morph são 700 e 800", () => {
    expect(twoColumnProgress(699)).toBe(0);
    expect(twoColumnProgress(700)).toBe(0);
    expect(twoColumnProgress(750)).toBe(0.5);
    expect(twoColumnProgress(800)).toBe(1);
    expect(twoColumnProgress(801)).toBe(1);
  });

  test("larguras pequenas e o preset de 1 coluna ficam em 0", () => {
    expect(twoColumnProgress(320)).toBe(0);
    expect(twoColumnProgress(380)).toBe(0);
  });

  test("o preset de 2 colunas (820) é 2 colunas PURAS", () => {
    expect(twoColumnProgress(820)).toBe(1);
  });

  test("dentro do vão cresce com a largura", () => {
    expect(twoColumnProgress(725)).toBeCloseTo(0.15625, 6);
    expect(twoColumnProgress(775)).toBeCloseTo(0.84375, 6);
  });
});

describe("liveTwoColumnProgress", () => {
  test("pinado em 2 colunas, a reversão é simétrica no vão 600…700", () => {
    expect(liveTwoColumnProgress(700, "twoColumn")).toBe(1);
    expect(liveTwoColumnProgress(699, "twoColumn")).toBeCloseTo(0.999702, 6);
    expect(liveTwoColumnProgress(650, "twoColumn")).toBe(0.5);
    expect(liveTwoColumnProgress(600, "twoColumn")).toBe(0);
    expect(liveTwoColumnProgress(590, "twoColumn")).toBe(0);
  });

  test("pinado em 1 coluna ou no dock vale a curva de ida", () => {
    expect(liveTwoColumnProgress(650, "oneColumn")).toBe(0);
    expect(liveTwoColumnProgress(650, "dock")).toBe(0);
    expect(liveTwoColumnProgress(750, "oneColumn")).toBe(0.5);
  });
});

describe("snappedTallSurface", () => {
  test("o meio do vão decide, em 750", () => {
    expect(snappedTallSurface(749)).toBe("oneColumn");
    expect(snappedTallSurface(750)).toBe("twoColumn");
  });
});

describe("preferredPanelWidth", () => {
  test("os três regimes: piso 240, rampa 0.38·w, teto 320", () => {
    expect(preferredPanelWidth(600)).toBe(240);
    expect(preferredPanelWidth(631)).toBe(240);
    expect(preferredPanelWidth(700)).toBeCloseTo(266, 6);
    expect(preferredPanelWidth(750)).toBeCloseTo(285, 6);
    expect(preferredPanelWidth(800)).toBeCloseTo(304, 6);
    expect(preferredPanelWidth(843)).toBe(320);
    expect(preferredPanelWidth(1000)).toBe(320);
  });
});

describe("coverWidth / panelWidth", () => {
  test("no preset 820×560 o teto quadrado NÃO morde", () => {
    expect(coverWidth(820, 560)).toBeCloseTo(508.4, 6);
    expect(panelWidth(820, 560)).toBeCloseTo(311.6, 6);
  });

  test("a trava de capa QUADRADA: 900×500 dá 500×500, e o painel fica com 400", () => {
    expect(coverWidth(900, 500)).toBe(500);
    // O painel recebe MAIS que o preferido (320) — ele fica com o RESTO.
    expect(panelWidth(900, 500)).toBe(400);
  });

  test("a capa nunca fica mais larga que alta, por mais larga que seja a janela", () => {
    expect(coverWidth(820, 400)).toBe(400);
    expect(panelWidth(820, 400)).toBe(420);
    expect(coverWidth(2000, 300)).toBe(300);
    expect(panelWidth(2000, 300)).toBe(1700);
  });

  test("capa e painel somam a janela inteira", () => {
    expect(coverWidth(900, 500) + panelWidth(900, 500)).toBe(900);
    expect(coverWidth(1000, 1000) + panelWidth(1000, 1000)).toBe(1000);
  });
});

describe("columnSplit", () => {
  test("em 1 coluna a capa é a janela inteira e o painel tem largura 0", () => {
    expect(columnSplit(380, 600, twoColumnProgress(380))).toEqual({ cover: 380, panel: 0 });
    expect(columnSplit(700, 560, twoColumnProgress(700))).toEqual({ cover: 700, panel: 0 });
  });

  test("em 750×560 (p=0.5) a capa vai até 607.5 e o painel tem 142.5", () => {
    const split = columnSplit(750, 560, twoColumnProgress(750));
    expect(split.cover).toBeCloseTo(607.5, 6);
    expect(split.panel).toBeCloseTo(142.5, 6);
  });

  test("em 820×560 assentado bate com coverWidth/panelWidth", () => {
    const split = columnSplit(820, 560, twoColumnProgress(820));
    expect(split.cover).toBeCloseTo(508.4, 6);
    expect(split.panel).toBeCloseTo(311.6, 6);
  });
});

describe("lyricsRect", () => {
  test("1 coluna: entre a barra de cromo (38) e o rodapé (84), sobre a capa", () => {
    expect(lyricsRect(380, 600, twoColumnProgress(380))).toEqual({
      x: 0,
      y: 38,
      width: 380,
      height: 478,
    });
  });

  test("2 colunas: coluna de vidro de altura CHEIA, y=0", () => {
    const rect = lyricsRect(820, 560, twoColumnProgress(820));
    expect(rect.x).toBeCloseTo(508.4, 6);
    expect(rect.y).toBe(0);
    expect(rect.width).toBeCloseTo(311.6, 6);
    expect(rect.height).toBe(560);
  });

  test("em 2 colunas a letra é MAIS ALTA que em 1 coluna na mesma janela", () => {
    // 560 contra 560 - 38 - 84 = 438.
    expect(lyricsRect(820, 560, 1).height).toBe(560);
    expect(lyricsRect(820, 560, 0).height).toBe(438);
  });

  test("no meio do morph a letra ATRAVESSA a fronteira das colunas", () => {
    // 750×560: a capa vai até 607.5, mas a letra já começa em 303.75.
    const rect = lyricsRect(750, 560, twoColumnProgress(750));
    expect(rect.x).toBeCloseTo(303.75, 6);
    expect(rect.y).toBe(19);
    expect(rect.width).toBeCloseTo(446.25, 6);
    expect(rect.height).toBe(491);
  });

  /**
   * As fronteiras dos RAMOS não são 700 e 800: `make()` troca em p ≤ 0.001 e
   * p ≥ 0.999, o que pela inversa do smoothstep cai em w ≈ 701.8 e w ≈ 798.2.
   */
  test("701.5 ainda é 1 coluna pura; 702 já está na fórmula contínua", () => {
    expect(lyricsRect(701.5, 560, twoColumnProgress(701.5)).y).toBe(38);
    expect(lyricsRect(702, 560, twoColumnProgress(702)).y).toBeLessThan(38);
    expect(lyricsRect(702, 560, twoColumnProgress(702)).y).toBeGreaterThan(0);
  });

  test("798 ainda é contínuo; 799 já é 2 colunas puras — o salto de ~16pt", () => {
    // O ramo contínuo reserva `lyricsBottomPaddingTwoCol` (16); o ramo puro não.
    expect(lyricsRect(798, 560, twoColumnProgress(798)).height).toBeCloseTo(543.874496, 6);
    expect(lyricsRect(799, 560, twoColumnProgress(799)).height).toBe(560);
  });
});

describe("busca na coluna", () => {
  test("acima de 80 de painel a busca é dona da coluna, não da tela", () => {
    expect(searchOwnsColumn(81)).toBe(true);
    expect(searchOwnsColumn(400)).toBe(true);
  });

  test("no limiar e abaixo ela volta a cobrir a superfície", () => {
    // Exaustivo e exclusivo, como o par do gêmeo: 80 NÃO é coluna.
    expect(searchOwnsColumn(80)).toBe(false);
    expect(searchOwnsColumn(0)).toBe(false);
  });

  test("em uma coluna não há painel, então nunca é coluna", () => {
    const split = columnSplit(380, 600, 0);
    expect(split.panel).toBe(0);
    expect(searchOwnsColumn(split.panel)).toBe(false);
  });

  test("em duas colunas há painel de sobra", () => {
    const split = columnSplit(820, 560, 1);
    expect(searchOwnsColumn(split.panel)).toBe(true);
  });
});
