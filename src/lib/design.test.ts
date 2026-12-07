// Origem: lyric-overlay-plus 346c2e17:src/lib/design.test.ts
import { describe, expect, test } from "bun:test";
import {
  currentPreset,
  DEFAULT_LYRIC_TEXT_SCALE,
  formatTime,
  lineRole,
  lyricsFontSize,
  lyricsScrollInset,
  QUEUE_HEADER,
  QUEUE_LIST,
  QUEUE_PLATE,
  QUEUE_ROW,
  QUEUE_ROW_OPACITY,
  showsBodyToggle,
  WINDOW_PRESETS,
} from "./design";

/**
 * Os números aqui são ABSOLUTOS, nunca expressos em termos das constantes do
 * módulo. Um teste escrito contra a própria constante passa mesmo com a
 * constante errada — foi o que deixou um `700` virar `640` sem nenhum vermelho.
 * Os valores de referência saem de `LineaDesign.Layout` (Swift).
 */
describe("lyricsFontSize", () => {
  test("as pontas da rampa linear são exatas", () => {
    expect(lyricsFontSize(200, undefined, 1)).toBe(18);
    expect(lyricsFontSize(720, undefined, 1)).toBe(34);
  });

  test("abaixo de 200pt trava no piso em vez de encolher", () => {
    expect(lyricsFontSize(100, undefined, 1)).toBe(18);
    expect(lyricsFontSize(0, undefined, 1)).toBe(18);
  });

  test("acima de 720pt entra na segunda rampa, até 48pt", () => {
    expect(lyricsFontSize(1120, undefined, 1)).toBe(41);
    expect(lyricsFontSize(1520, undefined, 1)).toBe(48);
    expect(lyricsFontSize(4000, undefined, 1)).toBe(48);
  });

  test("o cartão de 360pt do rig pfb dá ~22.9pt", () => {
    expect(lyricsFontSize(360, undefined, 1)).toBeCloseTo(22.923, 3);
  });

  test("painel baixo limita pela altura, não pela largura", () => {
    // 720pt de largura pediria 34pt, mas uma faixa de 100pt de altura não
    // comporta o glifo (owner 2026-07-18).
    expect(lyricsFontSize(720, 100, 1)).toBeCloseTo(14, 9);
    // Piso de 14pt: nem uma faixa de 10pt desce abaixo disso.
    expect(lyricsFontSize(720, 10, 1)).toBe(14);
  });

  test("painel alto não é limitado pela altura", () => {
    expect(lyricsFontSize(360, 250, 1)).toBeCloseTo(22.923, 3);
  });

  test("a preferência de tamanho multiplica o resultado final", () => {
    expect(lyricsFontSize(720, undefined, 1.5)).toBe(51);
  });

  test("o default da preferência é large (1.2), não 1", () => {
    // O nativo cai em `.large` quando nada foi gravado. Um default 1 encolhe a
    // letra 20% — a captura de 2026-09-06 mediu 23pt onde o nativo dá 27.5pt.
    expect(DEFAULT_LYRIC_TEXT_SCALE).toBe(1.2);
    expect(lyricsFontSize(720, 400)).toBeCloseTo(40.8, 6);
    // O cartão pfb 360×372: painel de 250pt de altura.
    expect(lyricsFontSize(360, 250)).toBeCloseTo(27.508, 3);
  });
});

describe("lyricsScrollInset", () => {
  test("é 42% da altura do painel", () => {
    expect(lyricsScrollInset(250)).toBe(105);
  });

  test("painel baixo trava em 20pt", () => {
    expect(lyricsScrollInset(40)).toBe(20);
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

/**
 * A fila, com os números lidos linha a linha de `QueueBodyView` /`QueueRow`
 * no modo `fullBleed`. Mesma regra do resto do arquivo: valor absoluto, nunca
 * a constante — um teste contra a própria constante não vigia nada.
 */
describe("constantes da fila", () => {
  test("a placa de vidro em 1 coluna", () => {
    // `14 * (1 - p)` e `16 * (1 - p)` com `twoColumnProgress == 0`.
    expect(QUEUE_PLATE.inset).toBe(14);
    expect(QUEUE_PLATE.radius).toBe(16);
    // `Color(red: 0.07, green: 0.08, blue: 0.11)`.
    expect(QUEUE_PLATE.fallbackColor).toBe("#12141c");
    // `GlassOpacityPreference.defaultQueueFloor`.
    expect(QUEUE_PLATE.floorOpacity).toBe(0.55);
    // `GlassOpacityPreference.defaultQueue` — bem mais fraco que o chão.
    expect(QUEUE_ROW_OPACITY).toBe(0.04);
  });

  test("a linha da fila", () => {
    expect(QUEUE_ROW.thumb).toBe(48);
    expect(QUEUE_ROW.thumbRadius).toBe(8);
    expect(QUEUE_ROW.cardRadius).toBe(12);
    expect(QUEUE_ROW.gap).toBe(12);
    expect(QUEUE_ROW.paddingX).toBe(10);
    expect(QUEUE_ROW.paddingY).toBe(9);
    expect(QUEUE_ROW.titleSize).toBe(15);
    expect(QUEUE_ROW.artistSize).toBe(12.5);
    expect(QUEUE_ROW.artistOpacity).toBe(0.62);
    expect(QUEUE_ROW.controlOpacity).toBe(0.75);
    expect(QUEUE_ROW.controlSize).toBe(24);
    expect(QUEUE_ROW.spacing).toBe(8);
  });

  test("o cabeçalho e as margens da lista", () => {
    expect(QUEUE_HEADER.fontSize).toBe(12);
    expect(QUEUE_HEADER.opacity).toBe(0.55);
    expect(QUEUE_HEADER.tracking).toBe(0.6);
    expect(QUEUE_HEADER.paddingX).toBe(14);
    expect(QUEUE_HEADER.paddingTop).toBe(14);
    expect(QUEUE_HEADER.paddingBottom).toBe(6);
    expect(QUEUE_LIST.paddingX).toBe(10);
    expect(QUEUE_LIST.paddingBottom).toBe(12);
  });
});
