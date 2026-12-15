import { describe, expect, test } from "bun:test";
import { STRINGS, localeFrom, t } from "./i18n";

describe("i18n", () => {
  test("i18n_falls_back_to_english", () => {
    expect(localeFrom(["fr-FR", "de"])).toBe("en");
    expect(localeFrom([])).toBe("en");
    expect(localeFrom(["en-US", "pt-BR"])).toBe("en"); // the first language wins
  });

  test("portuguese of any region reads pt-BR", () => {
    expect(localeFrom(["pt-BR"])).toBe("pt-BR");
    expect(localeFrom(["pt-PT", "en"])).toBe("pt-BR");
    expect(localeFrom(["pt"])).toBe("pt-BR");
  });

  test("i18n_has_every_key_in_both_languages", () => {
    const en = Object.keys(STRINGS.en).sort();
    // The YouTube mode's strings (plan 5, Tasks 6 and 9).
    for (const key of ["openPlayer", "leavePlayer", "hideWindow", "tabLyrics", "tabQueue", "tabSearch", "addToQueue", "youtubeVideo", "keyTitle", "searchQuota", "unplayableEmbedBlocked", "minimize", "upNext", "videoBadge", "clearSearch"]) {
      expect(en).toContain(key);
    }
    expect(Object.keys(STRINGS["pt-BR"]).sort()).toEqual(en);
    for (const locale of ["en", "pt-BR"] as const) {
      for (const text of Object.values(STRINGS[locale])) expect(text.trim().length).toBeGreaterThan(0);
    }
  });

  test("t reads the requested language", () => {
    expect(t("noLyrics", "en")).toBe(STRINGS.en.noLyrics);
    expect(t("noLyrics", "pt-BR")).toBe(STRINGS["pt-BR"].noLyrics);
  });
});
