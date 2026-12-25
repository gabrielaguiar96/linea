// Origem: lyric-overlay-plus 346c2e17:src/lib/design.test.ts
import { describe, expect, test } from "bun:test";
import { formatTime, lineRole } from "./design";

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
