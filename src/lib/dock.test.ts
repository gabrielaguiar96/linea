// Origem: lyric-overlay-plus 346c2e17:src/lib/dock.test.ts
import { describe, expect, test } from "bun:test";
import { DEFAULT_LYRIC_TEXT_SCALE, lyricsFontSize } from "./design";
import {
  bottomDockHeight,
  DOCK_COVER_PLACEHOLDER,
  DOCK_COVER_RADIUS,
  DOCK_DEFAULT_HEIGHT,
  DOCK_GLASS_COVER_OPACITY,
  DOCK_GLASS_FALLBACK_COLOR,
  DOCK_HORIZONTAL_PADDING,
  DOCK_HOVER_DURATION_MS,
  DOCK_LINE_CURRENT_SCALE,
  DOCK_LINE_MIN_SCALE,
  DOCK_RESIZE_EDGE,
  DOCK_ROW_GAP,
  DOCK_THUMB_MAX,
  DOCK_THUMB_MIN,
  DOCK_TITLE_FONT_SIZE,
  DOCK_TITLE_MIN_SCALE,
  DOCK_TRANSPORT,
  DOCK_TRANSPORT_COLORS,
  DOCK_TRANSPORT_RESERVE,
  DOCK_WIRE_HEIGHT,
  dockBarHeight,
  dockEntryHeight,
  dockLineFitScale,
  dockLineWidth,
  dockLineX,
  dockThumbSize,
  expandTarget,
  expandVisible,
  HEIGHT_COMPACT_BAR,
  isDockSurface,
  shouldRecordTallPreset,
  skipVisible,
} from "./dock";

/**
 * Os números aqui são ABSOLUTOS, escritos à mão a partir do Swift — nunca
 * expressos em termos das constantes de `dock.ts`. Um teste escrito contra a
 * própria constante passa mesmo com a constante errada, e foi exatamente assim
 * que um `700` portado como `640` passou verde na fase 1.
 *
 * Fontes: `PlayingSurfaceGeometry.makeDock`, `DockMetrics.swift`,
 * `DockTransportPolicy.swift` e o ramo `dockBody` de `PlayingSurfaceView.swift`.
 */

describe("os valores portados, um a um", () => {
  /**
   * As funções abaixo só travam os números que ENTRAM numa conta, e nem todas
   * de forma única: `dockLineX(56) === 62` prova que padding + gap = 22, mas
   * 11 + 11 passaria igual; `dockLineWidth(420, 56) === 256` prova que reserva
   * + padding = 102, e 91 + 11 passaria igual. Os tamanhos de glifo e as cores
   * não entram em conta NENHUMA — trocar `playGlyph` por 18 ou o branco do
   * trilho por 0.35 ficava verde. Este bloco existe para que cada valor tenha
   * um vigia próprio, com a linha do Swift ao lado.
   */
  test("geometria da barra", () => {
    expect(HEIGHT_COMPACT_BAR).toBe(220); // DesignSystem.swift:494
    expect(DOCK_DEFAULT_HEIGHT).toBe(70); // DesignSystem.swift:497
    expect(DOCK_THUMB_MIN).toBe(28); // PlayingSurfaceGeometry.swift:39
    expect(DOCK_THUMB_MAX).toBe(56); // PlayingSurfaceGeometry.swift:38
    expect(DOCK_HORIZONTAL_PADDING).toBe(12); // PlayingSurfaceGeometry.swift:40
    expect(DOCK_ROW_GAP).toBe(10); // HStack(spacing: 10), PlayingSurfaceView.swift:434
    expect(DOCK_TRANSPORT_RESERVE).toBe(90); // transportW, PlayingSurfaceGeometry.swift:147
    expect(DOCK_COVER_RADIUS).toBe(8); // PlayingSurfaceView.swift:440
    expect(DOCK_WIRE_HEIGHT).toBe(3); // PlayingSurfaceView.swift:464
    expect(DOCK_RESIZE_EDGE).toBe(8); // ResizeFrameView.borderThickness
  });

  test("tipografia da linha e do título", () => {
    expect(DOCK_TITLE_FONT_SIZE).toBe(14); // PlayingSurfaceView.swift:493
    expect(DOCK_TITLE_MIN_SCALE).toBe(0.6); // PlayingSurfaceView.swift:498
    expect(DOCK_LINE_MIN_SCALE).toBe(0.4); // FloatingLyricLineView.swift:370
    expect(DOCK_LINE_CURRENT_SCALE).toBe(1.03); // FloatingLyricLineView.swift:119
    // O erro mais caro da fase 1, e no dock o pior em proporção: o default da
    // escala do usuário é LARGE. A cadeia largura→fonte abaixo escreve 1.2 à
    // mão, então sem esta linha nada prova que é ISTO que o componente passa.
    expect(DEFAULT_LYRIC_TEXT_SCALE).toBe(1.2);
  });

  test("caixas do transporte", () => {
    // transportCluster(playSize: 34, skipSize: 28, playFont: 13, skipFont: 12)
    expect(DOCK_TRANSPORT.play).toBe(34);
    expect(DOCK_TRANSPORT.playGlyph).toBe(13);
    expect(DOCK_TRANSPORT.skip).toBe(28);
    expect(DOCK_TRANSPORT.skipGlyph).toBe(12);
    expect(DOCK_TRANSPORT.gap).toBe(8); // HStack(spacing: 8), :740
    expect(DOCK_TRANSPORT.expand).toBe(24); // dockExpandWidth, :735
    expect(DOCK_TRANSPORT.expandHeight).toBe(26); // .frame(24, 26), :549
    expect(DOCK_TRANSPORT.expandGlyph).toBe(12); // :547
  });

  test("cores, convertidas do Color(red:green:blue:) do Swift", () => {
    // Color(red: 0.09, green: 0.07, blue: 0.06) → 23, 18, 15.
    expect(DOCK_TRANSPORT_COLORS.playGlyph).toBe("#17120f");
    expect(DOCK_TRANSPORT_COLORS.playFill).toBe("rgba(255,255,255,0.94)");
    expect(DOCK_TRANSPORT_COLORS.skip).toBe("rgba(255,255,255,0.92)");
    expect(DOCK_TRANSPORT_COLORS.expand).toBe("rgba(255,255,255,0.82)");
    expect(DOCK_TRANSPORT_COLORS.wireTrack).toBe("rgba(255,255,255,0.22)");
    expect(DOCK_TRANSPORT_COLORS.wirePlayed).toBe("#fff");
    // Color(red: 0.07, green: 0.08, blue: 0.11) → 18, 20, 28.
    expect(DOCK_GLASS_FALLBACK_COLOR).toBe("#12141c");
    expect(DOCK_COVER_PLACEHOLDER).toBe("rgba(255,255,255,0.06)"); // CoverFillImage.swift:32
  });

  test("vidro e hover", () => {
    expect(DOCK_GLASS_COVER_OPACITY).toBe(0.62); // GlassOpacityPreference.swift:45
    expect(DOCK_HOVER_DURATION_MS).toBe(160); // .easeInOut(duration: 0.16), :133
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

describe("dockThumbSize", () => {
  test("no preset 420×56 a miniatura é 40", () => {
    expect(dockThumbSize(56)).toBe(40);
  });

  test("com a Dock do macOS medida em 70 a miniatura é 54", () => {
    expect(dockThumbSize(70)).toBe(54);
  });

  test("o piso de 28 segura barras muito finas", () => {
    expect(dockThumbSize(44)).toBe(28);
    expect(dockThumbSize(30)).toBe(28);
    expect(dockThumbSize(0)).toBe(28);
  });

  test("o teto de 56 segura o topo da faixa", () => {
    expect(dockThumbSize(72)).toBe(56);
    expect(dockThumbSize(80)).toBe(56);
    // A faixa é limitada ANTES: uma janela de 200pt travada no dock ainda dá 56.
    expect(dockThumbSize(dockBarHeight(200))).toBe(56);
  });
});

describe("dockLineX e dockLineWidth", () => {
  test("a linha começa em 62 no preset 420×56", () => {
    expect(dockLineX(56)).toBe(62);
    expect(dockLineWidth(420, 56)).toBe(256);
  });

  test("com a barra em 70 a miniatura cresce e a linha estreita para 242", () => {
    expect(dockLineX(70)).toBe(76);
    expect(dockLineWidth(420, 70)).toBe(242);
  });

  test("uma janela estreita não devolve largura negativa", () => {
    expect(dockLineWidth(200, 56)).toBe(36);
    expect(dockLineWidth(100, 56)).toBe(0);
  });
});

describe("a cadeia largura → fonte da linha", () => {
  /**
   * O elo que mais dói quebrar: o dock NÃO passa `viewportHeight` para o
   * `lyricsFontSize`, então o corte por altura (`max(14, h * 0.14)`) não se
   * aplica — numa faixa de 56pt a linha é dimensionada em ~23.7pt e só cabe
   * porque encolhe. E a escala de texto default é LARGE (1.2), não medium.
   */
  test("420×56 dá 23.668pt na escala default", () => {
    expect(lyricsFontSize(dockLineWidth(420, 56), undefined, 1.2)).toBeCloseTo(23.668, 3);
  });

  test("420×70 dá 23.151pt", () => {
    expect(lyricsFontSize(dockLineWidth(420, 70), undefined, 1.2)).toBeCloseTo(23.151, 3);
  });

  test("passar a altura da faixa mudaria a aparência do dock — este é o valor errado", () => {
    // Documenta o defeito: com `viewportHeight = 56` o corte por altura entra
    // (56 * 0.14 = 7.84 → piso 14) e a linha cairia para 16.8pt.
    expect(lyricsFontSize(dockLineWidth(420, 56), 56, 1.2)).toBeCloseTo(16.8, 6);
  });
});

describe("dockLineFitScale", () => {
  test("o texto que já cabe não encolhe", () => {
    expect(dockLineFitScale(256, 200)).toBe(1);
    expect(dockLineFitScale(256, 256)).toBe(1);
  });

  test("encolhe na razão exata entre o disponível e o natural", () => {
    expect(dockLineFitScale(256, 512)).toBe(0.5);
    expect(dockLineFitScale(256, 320)).toBe(0.8);
  });

  test("o piso da linha é 40% — abaixo disso o Swift reticencia em vez de encolher mais", () => {
    expect(dockLineFitScale(256, 640)).toBe(0.4);
    expect(dockLineFitScale(256, 2560)).toBe(0.4);
  });

  test("o fallback de título tem piso próprio, 60%", () => {
    expect(dockLineFitScale(256, 640, 0.6)).toBe(0.6);
    expect(dockLineFitScale(256, 320, 0.6)).toBe(0.8);
  });

  test("texto ainda não medido (natural 0) não zera a fonte", () => {
    expect(dockLineFitScale(256, 0)).toBe(1);
  });

  test("rótulo ainda não medido (available 0) também não encolhe ao piso", () => {
    // A sonda mede num efeito e o rótulo num ResizeObserver: no primeiro
    // quadro o segundo ainda é 0. Sem a guarda a linha nascia a 0.4 e saltava.
    expect(dockLineFitScale(0, 512)).toBe(1);
    expect(dockLineFitScale(0, 0)).toBe(1);
  });

  test("a caixa alvo da linha desconta o realce de 1.03 do papel atual", () => {
    // `scaleEffect(1.03)` é aplicado DEPOIS do layout: mirar a largura cheia
    // deixaria a linha renderizando 3% maior que a caixa.
    expect(DOCK_LINE_CURRENT_SCALE).toBe(1.03);
    // 256pt de rótulo comportam 248.5pt de texto antes do realce.
    expect(256 / DOCK_LINE_CURRENT_SCALE).toBeCloseTo(248.544, 3);
    expect(dockLineFitScale(256 / DOCK_LINE_CURRENT_SCALE, 256)).toBeCloseTo(0.97087, 5);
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

describe("visibilidade do transporte", () => {
  test("no dock (reserveSkipSlots = false) prev/next só existem no hover", () => {
    expect(skipVisible(false, false)).toBe(false);
    expect(skipVisible(true, false)).toBe(true);
  });

  test("no 1-coluna (reserveSkipSlots = true) eles nunca colapsam", () => {
    expect(skipVisible(false, true)).toBe(true);
    expect(skipVisible(true, true)).toBe(true);
  });

  test("o expandir segue exatamente o mesmo regime dos skips", () => {
    expect(expandVisible(false, false)).toBe(false);
    expect(expandVisible(true, false)).toBe(true);
    expect(expandVisible(false, true)).toBe(true);
    expect(expandVisible(true, true)).toBe(true);
  });
});

describe("largura do cluster de transporte", () => {
  /**
   * O `HStack(spacing: 8)` mantém os TRÊS espaçamentos mesmo com os slots
   * colapsados a zero — é daí que saem 58 e 138, e é onde um port costuma
   * derivar sem ninguém notar.
   */
  const { play, skip, expand, gap } = DOCK_TRANSPORT;

  test("em repouso o cluster mede 58: só o play e os três espaçamentos", () => {
    expect(0 + gap + play + gap + 0 + gap + 0).toBe(58);
  });

  test("no hover mede 138", () => {
    expect(skip + gap + play + gap + skip + gap + expand).toBe(138);
  });

  test("sem botão de expandir são três filhos e dois espaçamentos: 50 e 106", () => {
    expect(0 + gap + play + gap + 0).toBe(50);
    expect(skip + gap + play + gap + skip).toBe(106);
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
