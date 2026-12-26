import { describe, expect, test } from "bun:test";
import { translationPill } from "./translationPill";

describe("the translation's pill", () => {
  test("it says that the translation is being made, and spins", () => {
    expect(translationPill({ status: "translating" }, "pt-BR")).toEqual({ of: "translation", text: "Traduzindo", label: "Traduzindo a letra", percent: null, kind: "working" });
    expect(translationPill({ status: "translating" }, "en")).toMatchObject({ text: "Translating", label: "Translating the lyrics" });
  });

  test("done it goes, and where there is none the person is told nothing", () => {
    expect(translationPill(null)).toBeNull();
    expect(translationPill({ status: "done" })).toBeNull();
    for (const reason of ["no-catalog", "language", "none", "later"]) expect(translationPill({ status: "unavailable", reason })).toBeNull();
  });
});
