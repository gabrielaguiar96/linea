// Origem: lyric-overlay-plus 346c2e17:src/lib/transport.test.ts
import { describe, expect, test } from "bun:test";
import {
  adjustedSeekFraction,
  adjustedVolumeFraction,
  clampVolumePercent,
  formatRemaining,
  fractionAtX,
  fractionToPositionMs,
  lyricSeekFraction,
  muteTapTargetPercent,
  nextRepeatMode,
  positionFraction,
  progressAccessibilityValue,
  progressAttributes,
  repeatAccessibilityValue,
  restingOpacity,
  scrubStep,
  shouldSendVolume,
  shuffleAccessibilityValue,
  stepUpTargetPercent,
  TRANSPORT_METRICS,
  transportScale,
  volumeAccessibilityValue,
  volumeFractionToPercent,
  wholePixels,
} from "./transport";

/**
 * Os números aqui são ABSOLUTOS, nunca escritos em termos das constantes do
 * módulo — um teste escrito contra a própria constante passa mesmo com a
 * constante errada. Os valores de referência saem de `LineaDesign.Layout` e
 * dos estáticos de `FloatingPlayerScrubber` / `FloatingPlayerVolume` /
 * `FloatingPlayerControls` (Swift).
 */

describe("fração ↔ posição", () => {
  test("metade de uma faixa de 200s é 100s", () => {
    expect(fractionToPositionMs(0.5, 200000)).toBe(100000);
  });

  test("arredonda, não trunca — o `.rounded()` de linea_control_drag", () => {
    // 0.3335 × 1000 = 333.5 → 334, não 333.
    expect(fractionToPositionMs(0.3335, 1000)).toBe(334);
  });

  test("a fração é presa em 0…1 antes de virar posição", () => {
    expect(fractionToPositionMs(-0.2, 1000)).toBe(0);
    expect(fractionToPositionMs(1.7, 1000)).toBe(1000);
  });

  test("sem duração conhecida não há posição nem progresso", () => {
    expect(fractionToPositionMs(0.5, 0)).toBe(0);
    expect(positionFraction(21000, 0)).toBe(0);
  });

  test("posição além do fim satura em 1", () => {
    expect(positionFraction(400000, 200000)).toBe(1);
    expect(positionFraction(50000, 200000)).toBe(0.25);
  });
});

describe("fractionAtX", () => {
  // Linear sobre a largura TOTAL do trilho, sem recuo pelo raio: é o mesmo
  // mapeamento de `fraction_in_slot` em linea_panel.rs.
  test("o meio do trilho é 0.5, as pontas são 0 e 1", () => {
    expect(fractionAtX(140, 40, 200)).toBe(0.5);
    expect(fractionAtX(40, 40, 200)).toBe(0);
    expect(fractionAtX(240, 40, 200)).toBe(1);
  });

  test("fora do trilho continua preso nas pontas", () => {
    expect(fractionAtX(-100, 40, 200)).toBe(0);
    expect(fractionAtX(9999, 40, 200)).toBe(1);
  });

  test("largura zero não vira divisão por zero", () => {
    expect(fractionAtX(40, 40, 0)).toBe(0);
  });
});

describe("formatRemaining", () => {
  test("leva o sinal: 3480000ms de faixa aos 21000ms restam -57:39", () => {
    expect(formatRemaining(21000, 3480000)).toBe("−57:39");
  });

  test("no fim exato é -0:00, e nunca passa disso", () => {
    expect(formatRemaining(1000, 1000)).toBe("−0:00");
    // Posição interpolada além do fim NÃO pode virar tempo negativo.
    expect(formatRemaining(5000, 1000)).toBe("−0:00");
  });

  test("o sinal é o menos tipográfico (U+2212), com a duração conhecida", () => {
    expect(formatRemaining(84_000, 227_000)).toBe("\u22122:23");
  });

  test("sem duração é travessão, não −0:00", () => {
    expect(formatRemaining(1000, 0)).toBe("—");
    expect(formatRemaining(0, 0)).toBe("—");
  });
});

describe("scrubStep", () => {
  // A regra que impede o player de raspar/acelerar o áudio: durante o arrasto
  // só a prévia anda.
  test("começar e mover só movem a prévia", () => {
    expect(scrubStep("begin", 0.25)).toEqual({ preview: 0.25, seek: null });
    expect(scrubStep("move", 0.8)).toEqual({ preview: 0.8, seek: null });
  });

  test("soltar comanda o seek e solta a prévia", () => {
    expect(scrubStep("end", 0.42)).toEqual({ preview: null, seek: 0.42 });
  });

  test("cancelar solta a prévia sem comandar nada", () => {
    expect(scrubStep("cancel", 0.42)).toEqual({ preview: null, seek: null });
  });

  test("um clique seco é começar + soltar no mesmo ponto", () => {
    expect(scrubStep("begin", 0.6).seek).toBe(null);
    expect(scrubStep("end", 0.6).seek).toBe(0.6);
  });

  test("a fração é presa em 0…1 em qualquer fase", () => {
    expect(scrubStep("move", -3)).toEqual({ preview: 0, seek: null });
    expect(scrubStep("end", 3)).toEqual({ preview: null, seek: 1 });
  });
});

describe("passos de acessibilidade", () => {
  test("um passo do scrubber é ±5% da faixa", () => {
    expect(adjustedSeekFraction(100000, 200000, true)).toBeCloseTo(0.55, 10);
    expect(adjustedSeekFraction(100000, 200000, false)).toBeCloseTo(0.45, 10);
  });

  test("as bordas não vazam", () => {
    expect(adjustedSeekFraction(0, 200000, false)).toBe(0);
    expect(adjustedSeekFraction(200000, 200000, true)).toBe(1);
  });

  test("sem duração não há passo — buscar às cegas arrancaria para t=0", () => {
    expect(adjustedSeekFraction(21000, 0, true)).toBe(null);
    expect(adjustedSeekFraction(21000, 0, false)).toBe(null);
  });

  test("o valor lido do progresso é 'decorrido de total'", () => {
    expect(progressAccessibilityValue(84000, 190000, "de")).toBe("1:24 de 3:10");
  });

  test("sem duração o valor lido é só o decorrido", () => {
    expect(progressAccessibilityValue(84000, 0, "de")).toBe("1:24");
  });

  test("um passo do volume é ±5%", () => {
    expect(adjustedVolumeFraction(70, true)).toBeCloseTo(0.75, 10);
    expect(adjustedVolumeFraction(70, false)).toBeCloseTo(0.65, 10);
    expect(adjustedVolumeFraction(0, false)).toBe(0);
    expect(adjustedVolumeFraction(100, true)).toBe(1);
  });
});

describe("volume", () => {
  test("a fração vira percentual arredondado e preso em 0…100", () => {
    expect(volumeFractionToPercent(0.705)).toBe(71);
    expect(volumeFractionToPercent(0.704)).toBe(70);
    expect(volumeFractionToPercent(-1)).toBe(0);
    expect(volumeFractionToPercent(2)).toBe(100);
  });

  test("o clamp direto também arredonda", () => {
    expect(clampVolumePercent(70.4)).toBe(70);
    expect(clampVolumePercent(-5)).toBe(0);
    expect(clampVolumePercent(140)).toBe(100);
  });

  test("o valor lido é o percentual com %", () => {
    expect(volumeAccessibilityValue(70)).toBe("70%");
    expect(volumeAccessibilityValue(140)).toBe("100%");
  });
});

describe("shouldSendVolume", () => {
  test("sem nada enviado antes, o primeiro valor sempre sai", () => {
    expect(shouldSendVolume(70, null)).toBe(true);
  });

  test("um ponto de diferença é engolido; dois passam", () => {
    expect(shouldSendVolume(71, 70)).toBe(false);
    expect(shouldSendVolume(69, 70)).toBe(false);
    expect(shouldSendVolume(72, 70)).toBe(true);
    expect(shouldSendVolume(68, 70)).toBe(true);
  });

  test("mudo e máximo sempre passam, mesmo colados no último", () => {
    expect(shouldSendVolume(0, 1)).toBe(true);
    expect(shouldSendVolume(100, 99)).toBe(true);
  });

  test("SAIR do mudo ou do máximo também sempre passa", () => {
    expect(shouldSendVolume(1, 0)).toBe(true);
    expect(shouldSendVolume(99, 100)).toBe(true);
  });
});

describe("pontas do volume", () => {
  test("com som, a ponta esquerda muda para zero", () => {
    expect(muteTapTargetPercent(70, null)).toBe(0);
    expect(muteTapTargetPercent(1, 40)).toBe(0);
  });

  test("mudo com nível guardado, restaura o nível", () => {
    expect(muteTapTargetPercent(0, 40)).toBe(40);
  });

  test("mudo sem nível guardado, vai para os 50% de segurança", () => {
    expect(muteTapTargetPercent(0, null)).toBe(50);
  });

  test("um nível guardado zerado não pode restaurar para o mudo", () => {
    expect(muteTapTargetPercent(0, 0)).toBe(1);
    expect(muteTapTargetPercent(0, 250)).toBe(100);
  });

  test("a ponta direita anda 10 pontos, nunca salta para o máximo", () => {
    expect(stepUpTargetPercent(70)).toBe(80);
    expect(stepUpTargetPercent(0)).toBe(10);
    expect(stepUpTargetPercent(95)).toBe(100);
    expect(stepUpTargetPercent(100)).toBe(100);
  });
});

describe("cluster de transporte", () => {
  test("as medidas de LineaDesign.Layout", () => {
    expect(TRANSPORT_METRICS.gap).toBe(6);
    expect(TRANSPORT_METRICS.toggleWidth).toBe(40);
    expect(TRANSPORT_METRICS.mainWidth).toBe(65);
    expect(TRANSPORT_METRICS.playIcon).toBe(32);
    expect(TRANSPORT_METRICS.skipIcon).toBe(24);
    expect(TRANSPORT_METRICS.toggleIcon).toBe(18);
    expect(TRANSPORT_METRICS.boxPadding).toBe(18);
    expect(TRANSPORT_METRICS.skipDisabledOpacity).toBe(0.4);
  });

  test("a largura de referência é 315 e não passa de 1", () => {
    expect(transportScale(315)).toBe(1);
    expect(transportScale(630)).toBe(1);
  });

  test("encolhe proporcionalmente abaixo da referência", () => {
    expect(transportScale(189)).toBeCloseTo(0.6, 10);
    expect(transportScale(252)).toBeCloseTo(0.8, 10);
  });

  test("o piso é 0.55, não zero", () => {
    expect(transportScale(100)).toBe(0.55);
    expect(transportScale(0)).toBe(0.55);
  });

  test("o toggle aceso não é esmaecido — o hover não pode imitar o estado", () => {
    expect(restingOpacity(false, false)).toBe(0.8);
    expect(restingOpacity(true, false)).toBe(1);
    expect(restingOpacity(false, true)).toBe(1);
    expect(restingOpacity(true, true)).toBe(1);
  });

  test("o ciclo do repetir é off → tudo → uma → off", () => {
    expect(nextRepeatMode("off")).toBe("all");
    expect(nextRepeatMode("all")).toBe("one");
    expect(nextRepeatMode("one")).toBe("off");
  });

  test("os valores lidos dos toggles são os de LineaStrings", () => {
    expect(repeatAccessibilityValue("off")).toBe("desativado");
    expect(repeatAccessibilityValue("all")).toBe("tudo");
    expect(repeatAccessibilityValue("one")).toBe("uma faixa");
    expect(shuffleAccessibilityValue(true)).toBe("ativado");
    expect(shuffleAccessibilityValue(false)).toBe("desativado");
  });
});

describe("lyricSeekFraction", () => {
  test("inverte a calibração — senão o toque acende a linha anterior", () => {
    // Linha em 30s, calibração +2s, faixa de 100s: o alvo é 32s, não 30s.
    expect(lyricSeekFraction(30_000, 100_000, 2_000)).toBeCloseTo(0.32, 5);
    expect(lyricSeekFraction(30_000, 100_000, -2_000)).toBeCloseTo(0.28, 5);
  });

  test("sem calibração é a razão direta", () => {
    expect(lyricSeekFraction(50_000, 100_000)).toBeCloseTo(0.5, 5);
  });

  test("duração desconhecida devolve 0 em vez de NaN", () => {
    expect(lyricSeekFraction(30_000, 0, 500)).toBe(0);
    expect(lyricSeekFraction(30_000, -1)).toBe(0);
  });

  test("prende nos extremos", () => {
    expect(lyricSeekFraction(200_000, 100_000)).toBe(1);
    expect(lyricSeekFraction(0, 100_000, -50_000)).toBe(0);
  });
});

describe("a barra de progresso", () => {
  test("a_progress_bar_without_seek_only_shows", () => {
    // R8: sem busca, ela só mostra — nem foco de teclado nem orientação de controle.
    const shown = progressAttributes(false, 60_000, 214_000);
    expect(shown.role).toBe("progressbar");
    expect(shown["aria-valuenow"]).toBe(28);
    expect(typeof shown["aria-valuetext"]).toBe("string");
    expect(shown["aria-valuetext"]).toContain("1:00");
    expect("tabindex" in shown).toBe(false);
    expect("aria-orientation" in shown).toBe(false);
    const seekable = progressAttributes(true, 60_000, 214_000);
    expect(seekable.role).toBe("slider");
    expect(seekable.tabindex).toBe(0);
    expect(seekable["aria-valuenow"]).toBe(28);
  });
});

describe("wholePixels", () => {
  test("the bar only stops at whole pixels, and at its two ends", () => {
    expect(wholePixels(0.5, 820)).toBe(0.5);
    expect(wholePixels(0.5004, 820)).toBe(0.5);
    expect(wholePixels(0.5007, 820)).toBe(411 / 820);
    expect(wholePixels(0, 820)).toBe(0);
    expect(wholePixels(1, 820)).toBe(1);
  });
  test("with no width yet the share is as it came", () => {
    expect(wholePixels(0.1234, 0)).toBe(0.1234);
  });
});
