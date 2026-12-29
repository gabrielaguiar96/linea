import { describe, expect, test } from "bun:test";
import { STRINGS, localeFrom, named, t } from "./i18n";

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
    for (const key of ["openHome", "oneColumn", "twoColumns", "viewMusic", "viewVideo", "hideWindow", "tabQueue", "tabSearch", "addToQueue", "youtubeVideo", "unplayableEmbedBlocked", "minimize", "upNext", "videoBadge", "songBadge", "clearSearch"]) {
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
    expect([t("nowPlayingSection", "pt-BR"), t("nowPlayingSection", "en")]).toEqual(["Tocando agora", "Now playing"]);
    expect([t("playedSection", "pt-BR"), t("playedSection", "en")]).toEqual(["Já tocadas", "Played"]);
    expect([t("tryingAgain", "pt-BR"), t("tryingAgain", "en")]).toEqual(["Tentando de novo…", "Trying again…"]);
  });

  test("a_song_is_named_as_it_is_written", () => {
    expect(named("removeSong", "Cash $& $1 Machine", "en")).toBe(STRINGS.en.removeSong.replace("{title}", () => "Cash $& $1 Machine"));
    for (const key of ["removeSong", "moveSongUp", "moveSongDown", "addSongToQueue", "songAddedToQueue"] as const) {
      for (const locale of ["en", "pt-BR"] as const) expect(named(key, "Gravity", locale)).toContain("Gravity");
    }
  });

  test("one_name_for_the_search_and_one_sentence_for_no_connection", () => {
    for (const locale of ["en", "pt-BR"] as const) {
      const texts = Object.values(STRINGS[locale]);
      expect(texts.filter((text) => /conex|connection|offline/i.test(text))).toEqual([STRINGS[locale].ytmusicOffline]);
      expect(texts.filter((text) => /Nada encontrado|Nothing found/i.test(text))).toEqual([STRINGS[locale].searchNothing]);
    }
  });

  // Owner, 2026-12-26: the screens explain nothing. One short line each, never a second sentence.
  test("every_text_is_one_short_line", () => {
    for (const locale of ["en", "pt-BR"] as const) {
      expect(Object.values(STRINGS[locale]).filter((text) => text.length > 42 || /[.:!?] /.test(text))).toEqual([]);
    }
  });

  test("t reads the requested language", () => {
    expect(t("noLyrics", "en")).toBe(STRINGS.en.noLyrics);
    expect(t("noLyrics", "pt-BR")).toBe(STRINGS["pt-BR"].noLyrics);
  });
});
