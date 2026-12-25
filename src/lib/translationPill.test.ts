import { describe, expect, test } from "bun:test";
import { translationPill, translationPillIsCue } from "./translationPill";

describe("the translation's pill", () => {
  test("a download fills the ring, and its words keep the percent out of the text", () => {
    expect(translationPill({ status: "preparing", percent: 42 }, "pt-BR")).toEqual({
      of: "translation",
      text: "Preparando tradução",
      label: "Preparando a tradução · baixando o tradutor 42%",
      percent: 42,
      kind: "working",
    });
  });

  test("before the download and while the model loads the ring spins", () => {
    for (const percent of [0, 100]) {
      expect(translationPill({ status: "preparing", percent }, "en")).toMatchObject({ text: "Preparing translation", label: "Preparing the translation", percent: null, kind: "working" });
    }
  });

  test("the lines that came fill the ring", () => {
    expect(translationPill({ status: "translating", done: 12, total: 48 }, "pt-BR")).toMatchObject({ text: "Traduzindo", label: "Traduzindo a letra · 12 de 48 linhas", percent: 25, kind: "working" });
    expect(translationPill({ status: "translating", done: 0, total: 0 }, "en")?.percent).toBeNull();
  });

  test("done it goes, and lyrics that need none or have none say nothing", () => {
    expect(translationPill(null)).toBeNull();
    expect(translationPill({ status: "done" })).toBeNull();
    for (const reason of ["same-language", "language"]) expect(translationPill({ status: "unavailable", reason })).toBeNull();
  });

  test("an engine that cannot be had is said once, with its reason", () => {
    const labels = ["model", "runtime", "unsupported", "windows-runtime"].map((reason) => {
      const status = { status: "unavailable", reason } as const;
      expect(translationPillIsCue(status)).toBe(true);
      expect(translationPill(status, "pt-BR")).toMatchObject({ text: "Tradução indisponível", kind: "plain", percent: null });
      return translationPill(status, "pt-BR")!.label;
    });
    expect(labels).toEqual([
      "Não foi possível baixar o tradutor",
      "Não foi possível preparar o tradutor neste computador",
      "Não foi possível preparar o tradutor neste computador",
      "O tradutor precisa do Visual C++ Redistributable, que falta neste Windows",
    ]);
    expect(translationPillIsCue({ status: "translating", done: 1, total: 2 })).toBe(false);
  });
});
