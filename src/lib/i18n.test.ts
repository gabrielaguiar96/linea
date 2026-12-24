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
    for (const key of ["openPlayer", "oneColumn", "twoColumns", "viewMusic", "viewVideo", "hideWindow", "tabLyrics", "tabQueue", "tabSearch", "addToQueue", "youtubeVideo", "unplayableEmbedBlocked", "minimize", "upNext", "videoBadge", "songBadge", "clearSearch"]) {
      expect(en).toContain(key);
    }
    // The API key's strings went with the key (the 🔍 searches YouTube Music only).
    for (const key of ["keySettings", "keyTitle", "keyPlaceholder", "keySave", "keyRemove", "keyPresent", "keyAbsent", "keySaveFailed", "searchQuota", "searchKeyRejected"]) {
      expect(en).not.toContain(key);
    }
    expect([STRINGS.en.songBadge, STRINGS["pt-BR"].songBadge, STRINGS.en.videoBadge, STRINGS["pt-BR"].videoBadge]).toEqual(["Song", "Música", "Video", "Vídeo"]);
    expect(Object.keys(STRINGS["pt-BR"]).sort()).toEqual(en);
    for (const locale of ["en", "pt-BR"] as const) {
      for (const text of Object.values(STRINGS[locale])) expect(text.trim().length).toBeGreaterThan(0);
    }
  });

  test("the_redesign_texts", () => {
    expect([t("openPlayer", "pt-BR"), t("openPlayer", "en")]).toEqual(["Tocar pelo YouTube", "Play with YouTube"]);
    expect([t("playSomething", "pt-BR"), t("playSomething", "en")]).toEqual([
      "Toque uma música em qualquer player e a letra aparece aqui",
      "Play a song in any player and the lyrics show up here",
    ]);
    expect([t("nowPlayingSection", "pt-BR"), t("nowPlayingSection", "en")]).toEqual(["Tocando agora", "Now playing"]);
    expect([t("playedSection", "pt-BR"), t("playedSection", "en")]).toEqual(["Já tocadas", "Played"]);
    // The no-lyrics screen's retry, on the stalled line's one row: "A letra não carregou · Tentando de novo…".
    expect([t("tryingAgain", "pt-BR"), t("tryingAgain", "en")]).toEqual(["Tentando de novo…", "Trying again…"]);
  });

  test("t reads the requested language", () => {
    expect(t("noLyrics", "en")).toBe(STRINGS.en.noLyrics);
    expect(t("noLyrics", "pt-BR")).toBe(STRINGS["pt-BR"].noLyrics);
  });
});
