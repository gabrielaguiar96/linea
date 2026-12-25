// Origem: lyric-overlay-plus 346c2e17:src/lib/instrumental.test.ts
import { describe, expect, test } from "bun:test";
import {
  DEFAULT_INSTRUMENTAL_THRESHOLD_MS,
  dotsBetween,
  estimatedSungHoldMs,
  INSTRUMENTAL_DOT_GAP,
  INSTRUMENTAL_DOT_SIZE,
  INSTRUMENTAL_LYRIC_DOTS,
  INSTRUMENTAL_ROW_WIDTH,
  INSTRUMENTAL_SMOOTHING_MS,
  instrumentalDisplayLines,
  instrumentalEndsAtMs,
  instrumentalFillProgress,
  instrumentalRowWidth,
  type LyricLine,
  measuredPaceMs,
  type WordTimestamp,
} from "./instrumental";

/**
 * Portado de `InstrumentalWindowsTests.swift` + `InstrumentalFillTests` +
 * `InstrumentalPaceTests`.
 *
 * Os números aqui são ABSOLUTOS de propósito: `expect(hold).toBe(HOLD_DWELL)`
 * é auto-consistente e passa mesmo com a constante portada errada — foi assim
 * que um 700 virou 640 sem nenhum vermelho na fase 1.
 */

function line(id: string, ts: number | null, words?: WordTimestamp[]): LyricLine {
  return { id, text: id, timestampMs: ts, words };
}

function derive(
  lines: LyricLine[],
  { synced = true, approximateTiming = false, durationMs = 0 } = {},
): LyricLine[] {
  return instrumentalDisplayLines(lines, { synced, approximateTiming, durationMs });
}

describe("as bolinhas na letra", () => {
  test("seguem o desenho: 13 px de diâmetro e 27 de centro a centro", () => {
    // lote 2, quadro "instrumental", medido na escala do quadro (2,123 px de tela por px do desenho).
    expect(INSTRUMENTAL_LYRIC_DOTS.size).toBe(13);
    expect(INSTRUMENTAL_LYRIC_DOTS.size + INSTRUMENTAL_LYRIC_DOTS.gap).toBe(27);
    expect(instrumentalRowWidth(INSTRUMENTAL_LYRIC_DOTS.size, INSTRUMENTAL_LYRIC_DOTS.gap)).toBe(67);
    // A bolinha ainda não cheia é um disco de branco 35%, como no desenho.
    expect(INSTRUMENTAL_LYRIC_DOTS.track).toBe(0.35);
  });
});

describe("tokens portados do Swift", () => {
  test("os números batem com DesignSystem.swift e InstrumentalWindows.swift", () => {
    expect(INSTRUMENTAL_DOT_SIZE).toBe(10);
    expect(INSTRUMENTAL_DOT_GAP).toBe(5);
    expect(INSTRUMENTAL_ROW_WIDTH).toBe(40);
    expect(instrumentalRowWidth(INSTRUMENTAL_DOT_SIZE, INSTRUMENTAL_DOT_GAP)).toBe(INSTRUMENTAL_ROW_WIDTH);
    expect(INSTRUMENTAL_SMOOTHING_MS).toBe(500);
    expect(DEFAULT_INSTRUMENTAL_THRESHOLD_MS).toBe(9000);
  });
});

describe("instrumentalDisplayLines — porteira", () => {
  test("documento não sincronizado passa intacto", () => {
    const out = derive([line("a", 0), line("b", 20000)], { synced: false });
    expect(out.map((l) => l.id)).toEqual(["a", "b"]);
  });

  test("tempo fabricado (approximateTiming) passa intacto", () => {
    // A passada uniforme fabricaria uma janela entre TODAS as linhas.
    const out = derive([line("a", 0), line("b", 12000), line("c", 24000)], {
      approximateTiming: true,
    });
    expect(out.map((l) => l.id)).toEqual(["a", "b", "c"]);
  });

  test("lista vazia continua vazia", () => {
    expect(derive([])).toEqual([]);
  });
});

describe("instrumentalDisplayLines — quebras", () => {
  test("vão longo insere a quebra no fim estimado do canto", () => {
    // Só-texto: início = 0 + 2000 de permanência; silêncio = 15000 - 2000 = 13000 ≥ 9000.
    const out = derive([line("a", 0), line("b", 15000)]);
    expect(out.length).toBe(3);
    expect(out[1].isInstrumental).toBe(true);
    expect(out[1].id).toBe("__instr__break-0-2000");
    expect(out[1].timestampMs).toBe(2000);
    expect(out[1].text).toBe("");
    expect(out.map((l) => l.text).filter((t) => t.length > 0)).toEqual(["a", "b"]);
  });

  test("vão curto não insere nada", () => {
    // silêncio = 6000 - 2000 = 4000 < 9000.
    const out = derive([line("a", 0), line("b", 6000)]);
    expect(out.length).toBe(2);
    expect(out.some((l) => l.isInstrumental === true)).toBe(false);
  });

  test("o vão cru não conta: o que conta é o silêncio depois da última palavra", () => {
    // Começo-a-começo são 10000, mas o canto vai até 6000 → silêncio real 4000.
    // É a "pausa curta depois de uma linha rápida" (dono ao vivo 2026-07-18).
    const words = [{ text: "hi", startMs: 100, endMs: 6000 }];
    const out = derive([line("a", 0, words), line("b", 10000)]);
    expect(out.some((l) => l.isInstrumental === true)).toBe(false);
  });

  test("com tempo por palavra a quebra começa no fim exato da última palavra", () => {
    // silêncio = 15000 - 3500 = 11500 ≥ 9000.
    const words = [{ text: "hi", startMs: 100, endMs: 3500 }];
    const out = derive([line("a", 0, words), line("b", 15000)]);
    expect(out[1].timestampMs).toBe(3500);
  });

  test("`words: []` não é tempo por palavra — cai na estimativa", () => {
    // `[]` é TRUTHY em JS e chega em toda linha do lrclib (o campo não tem
    // `skip_serializing_if`). Sem o teste de tamanho, `words[last]` explodiria.
    const out = derive([line("a", 0, []), line("b", 15000)]);
    expect(out[1].timestampMs).toBe(2000);
  });
});

describe("instrumentalDisplayLines — intro e outro", () => {
  test("primeira linha tardia ganha intro desde t=0", () => {
    const out = derive([line("a", 10000), line("b", 13000)]);
    expect(out[0].isInstrumental).toBe(true);
    expect(out[0].timestampMs).toBe(0);
    expect(out[0].id).toBe("__instr__intro-0");
  });

  test("primeira linha cedo não ganha intro", () => {
    const out = derive([line("a", 3000), line("b", 12000)]);
    expect(out[0].isInstrumental).toBeUndefined();
  });

  test("sobra suficiente no fim vira outro", () => {
    // início = 5000 + 2000 = 7000; resto = 20000 - 7000 = 13000 ≥ 9000.
    const out = derive([line("a", 0), line("b", 5000)], { durationMs: 20000 });
    const last = out[out.length - 1];
    expect(last.isInstrumental).toBe(true);
    expect(last.timestampMs).toBe(7000);
    expect(last.id).toBe("__instr__outro-7000");
  });

  test("sobra curta não vira outro", () => {
    // resto = 9000 - 7000 = 2000 < 9000.
    const out = derive([line("a", 0), line("b", 5000)], { durationMs: 9000 });
    expect(out[out.length - 1].isInstrumental).toBeUndefined();
  });

  test("duração desconhecida (0) nunca gera outro", () => {
    // Apple Music HLS não reporta duração — e é o default do painel.
    const out = derive([line("a", 0), line("b", 5000)], { durationMs: 0 });
    expect(out[out.length - 1].isInstrumental).toBeUndefined();
  });
});

describe("instrumentalDisplayLines — linha longa só-texto", () => {
  // Dono ao vivo 2026-08-02 ("Nobody's Son"): linha longa ainda sendo cantada
  // e as bolinhas já tomavam a tela, porque a permanência era um 2s fixo.
  const longText = "There's nobody's son that could ever love me like you do";

  test("vão médio depois de linha longa não corta o cantor", () => {
    const out = instrumentalDisplayLines(
      [
        { id: "long", text: longText, timestampMs: 0 },
        { id: "next", text: "in", timestampMs: 12000 },
      ],
      { synced: true, approximateTiming: false, durationMs: 0 },
    );
    expect(out.some((l) => l.isInstrumental === true)).toBe(false);
  });

  test("instrumental de verdade entra, mas depois do fim estimado do canto", () => {
    const out = instrumentalDisplayLines(
      [
        { id: "long", text: longText, timestampMs: 0 },
        { id: "next", text: "in", timestampMs: 25000 },
      ],
      { synced: true, approximateTiming: false, durationMs: 0 },
    );
    const instr = out.find((l) => l.isInstrumental === true);
    expect(instr).toBeDefined();
    // 11 palavras × 450 = 4950, bem acima do piso de 2000.
    expect(instr?.timestampMs).toBe(4950);
  });
});

describe("measuredPaceMs", () => {
  test("é a mediana dos vãos cantados, ignorando o instrumental", () => {
    const lines = [
      line("a", 0),
      line("b", 4000),
      line("c", 8000),
      line("d", 12000),
      line("e", 16000),
      // Vão de 30s: instrumental, não mede canto — fora da mediana.
      line("f", 46000),
    ];
    expect(measuredPaceMs(lines, 9000)).toBe(4000);
  });

  test("ordena por VALOR, não como texto", () => {
    // Ordenação lexicográfica devolveria 1200 aqui ("1200" < "3000" < "800").
    const lines = [line("a", 0), line("b", 800), line("c", 4000), line("d", 5200), line("e", 8200)];
    // vãos = [800, 3200, 1200, 3000] → ordenados [800, 1200, 3000, 3200] → índice 2.
    expect(measuredPaceMs(lines, 9000)).toBe(3000);
  });

  test("poucos vãos não dão mediana honesta", () => {
    expect(measuredPaceMs([line("a", 0), line("b", 4000)], 9000)).toBeNull();
  });

  test("linhas sem tempo não entram na conta", () => {
    const lines = [line("a", 0), line("b", null), line("c", 8000), line("d", 12000)];
    expect(measuredPaceMs(lines, 9000)).toBeNull();
  });
});

describe("estimatedSungHoldMs", () => {
  test("linha curta sem ritmo medido cai no piso", () => {
    expect(estimatedSungHoldMs("Ooooh")).toBe(2000);
  });

  test("o ritmo medido segura a linha curta sustentada", () => {
    // Numa música cujas linhas duram 5s, "Ooooh" também dura ~5s.
    expect(estimatedSungHoldMs("Ooooh", 5000)).toBe(5000);
  });

  test("linha prolixa vence o ritmo — ele é piso, não teto", () => {
    const long = "uma linha bem mais longa do que a media desta musica inteira aqui";
    // 13 palavras × 450 = 5850 > 3000.
    expect(estimatedSungHoldMs(long, 3000)).toBe(5850);
  });

  test("o teto vale mesmo para um ritmo absurdo", () => {
    expect(estimatedSungHoldMs("x", 60000)).toBe(12000);
  });

  test("o teto vale mesmo para um paredão de texto", () => {
    const wall = new Array(80).fill("palavra").join(" ");
    expect(estimatedSungHoldMs(wall)).toBe(12000);
  });
});

describe("instrumentalFillProgress", () => {
  test("sem alvo (outro) não há avanço", () => {
    expect(instrumentalFillProgress(5000, 0, null)).toBe(0);
  });

  test("antes do vão o avanço é zero", () => {
    expect(instrumentalFillProgress(1000, 2000, 10000)).toBe(0);
  });

  test("no fim do vão o avanço é cheio", () => {
    expect(instrumentalFillProgress(10000, 2000, 10000)).toBe(1);
  });

  test("no meio do vão o avanço é metade", () => {
    // 2000…10000 (8s); 6000 é o meio.
    expect(instrumentalFillProgress(6000, 2000, 10000)).toBeCloseTo(0.5, 5);
  });

  test("passar do fim não estoura 1", () => {
    expect(instrumentalFillProgress(12000, 2000, 10000)).toBe(1);
  });

  test("um alvo antes do início não avança", () => {
    expect(instrumentalFillProgress(5000, 10000, 4000)).toBe(0);
  });

  test("a varredura é ÚNICA sobre os 40pt: em 0.5 a máscara pega meia bolinha", () => {
    // A segunda bolinha ocupa 15…25px; 40 × 0.5 = 20px cai NO MEIO dela.
    // Encher bolinha por bolinha (floor(p × 3)) é o desenho recusado
    // pelo dono em 2026-07-18.
    const mask = 40 * instrumentalFillProgress(6000, 2000, 10000);
    expect(mask).toBeCloseTo(20, 5);
    expect(mask).toBeGreaterThan(15);
    expect(mask).toBeLessThan(25);
  });
});

describe("instrumentalEndsAtMs", () => {
  test("uma quebra aponta para o começo da próxima linha", () => {
    const out = derive([line("a", 0), line("b", 15000)]);
    expect(instrumentalEndsAtMs(out, 1)).toBe(15000);
  });

  test("o outro é a última linha e não tem alvo", () => {
    const out = derive([line("a", 0), line("b", 5000)], { durationMs: 20000 });
    expect(instrumentalEndsAtMs(out, out.length - 1)).toBeNull();
  });

  test("linha comum não tem alvo nenhum", () => {
    const out = derive([line("a", 0), line("b", 15000)]);
    expect(instrumentalEndsAtMs(out, 0)).toBeNull();
    expect(instrumentalEndsAtMs(out, 2)).toBeNull();
  });

  test("índice fora da lista devolve null", () => {
    expect(instrumentalEndsAtMs([], 0)).toBeNull();
  });
});

describe("fixture do rig (SnapshotRigTests.testInstrumentalIndicator)", () => {
  // O caso que produz instrumental-panel.png / instrumental-dock.png:
  // duas linhas com vão de 12s, duração 30s, relógio semeado em 6000.
  const fixture = instrumentalDisplayLines(
    [
      { id: "a", text: "primeira linha", timestampMs: 0 },
      { id: "b", text: "segunda linha", timestampMs: 12000 },
    ],
    { synced: true, approximateTiming: false, durationMs: 30000 },
  );

  test("produz a quebra em 2000 e o outro em 14000", () => {
    expect(fixture.map((l) => l.id)).toEqual([
      "a",
      "__instr__break-0-2000",
      "b",
      "__instr__outro-14000",
    ]);
  });

  test("em 6000ms a quebra está 40% preenchida = 16px de máscara", () => {
    const endsAt = instrumentalEndsAtMs(fixture, 1);
    expect(endsAt).toBe(12000);
    const progress = instrumentalFillProgress(6000, 2000, endsAt);
    expect(progress).toBeCloseTo(0.4, 5);
    expect(40 * progress).toBeCloseTo(16, 5);
  });

  test("o outro fica estático — não há próxima linha para mirar", () => {
    expect(instrumentalEndsAtMs(fixture, 3)).toBeNull();
    expect(instrumentalFillProgress(20000, 14000, null)).toBe(0);
  });
});

test("the_dots_go_from_the_lyrics_size_to_the_bars_and_never_past_either", () => {
  expect(dotsBetween(0, 20)).toEqual({ size: INSTRUMENTAL_LYRIC_DOTS.size, gap: INSTRUMENTAL_LYRIC_DOTS.gap, down: 0 });
  expect(dotsBetween(1, 20)).toEqual({ size: INSTRUMENTAL_DOT_SIZE, gap: INSTRUMENTAL_DOT_GAP, down: 5 });
  expect(dotsBetween(0.5, 20)).toEqual({ size: 11.5, gap: 9.5, down: 2.5 });
  expect(dotsBetween(1.02, 20)).toEqual(dotsBetween(1, 20));
});
