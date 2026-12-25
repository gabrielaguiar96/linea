// Origem: lyric-overlay-plus 88cc64d6:browser-extension/content-script.test.js
import { describe, expect, test } from "bun:test";
import { AGREED, DETAILS, PAGE_WORLD, page, video, YOUTUBE } from "./page.js";

const AD = { ".html5-video-player.ad-showing": {} };
const MUSIC = "https://music.youtube.com/";

describe("which page", () => {
  const { detectProvider, videoIdOf } = page().load().provider;

  test("youtube_and_youtube_music_are_told_apart", () => {
    expect(detectProvider("https://music.youtube.com/watch?v=test")).toBe("youtube-music");
    expect(detectProvider("https://www.youtube.com/watch?v=test")).toBe("youtube");
    expect(detectProvider("https://www.youtube.com.evil.example/watch?v=test")).toBeNull();
  });

  test("only_a_page_of_one_video_names_it", () => {
    expect(videoIdOf(YOUTUBE)).toBe("lineaext001");
    expect(videoIdOf("https://www.youtube.com/shorts/abc123")).toBe("abc123");
    expect(videoIdOf("https://www.youtube.com/")).toBeNull();
    expect(videoIdOf("https://www.youtube.com/results?search_query=jade&v=x")).toBeNull();
  });
});

describe("an ad", () => {
  const isAd = (select, mediaMs, details = DETAILS) => page({ select, details }).load().player.isAd("lineaext001", mediaMs);
  const seen = (visible) => ({ checkVisibility: () => visible });

  test("the_players_mark_is_one", () => expect(isAd(AD, NaN)).toBe(true));

  test("a_hidden_advertisement_module_is_not_one", () => {
    expect(isAd({ ".ytp-ad-module": seen(false) }, 340_101, { ...DETAILS, videoId: "previous000" })).toBe(false);
  });

  test("a_visible_one_is_found_beside_a_hidden_one", () => expect(isAd({ ".ytp-ad-module": [seen(false), seen(true)] }, NaN)).toBe(true));

  test("a_media_much_shorter_than_the_video_is_one", () => {
    expect(isAd({}, 29_700)).toBe(true);
    expect(isAd({}, 214_900)).toBe(false);
  });

  test("one_as_long_as_the_video_or_longer_is_one_by_the_players_mark", () => {
    for (const mediaMs of [180_000, 208_000, 240_000]) {
      expect(isAd(AD, mediaMs)).toBe(true);
      expect(isAd({}, mediaMs)).toBe(false);
    }
  });

  test("the_mark_left_behind_is_not_believed_once_the_video_is_back", () => {
    expect(isAd(AD, 214_900)).toBe(false);
    expect(isAd(AD, 15_000)).toBe(true);
    // The player tells whole seconds.
    expect(isAd(AD, 216_900)).toBe(false);
    // A live one has no length to compare.
    expect(isAd({}, Infinity, { ...DETAILS, lengthSeconds: 0 })).toBe(false);
  });
});

describe("the report", () => {
  const reportOf = (options) => {
    const tab = page({ details: DETAILS, ...options });
    return tab.load().report.makeReport({ hideCaptionsPref: true });
  };

  test("every_content_script_loads_and_builds_a_report", () => {
    expect(reportOf()).toEqual({
      v: 1,
      provider: "youtube",
      videoId: "lineaext001",
      sessionTitle: "the cure",
      sessionArtist: "OliviaRodrigoVEVO",
      videoTitle: "the cure",
      videoArtist: "Olivia Rodrigo",
      durationMs: 215_500,
      positionMs: 42_250,
      positionAtMs: 1_800_000_000_000,
      ratePermille: 1_000,
      playing: true,
      ad: false,
      pageVisible: true,
      windowFocused: true,
      hideCaptionsPref: true,
      geometry: {
        screenX: 100, screenY: 50, outerWidth: 1440, outerHeight: 900, innerWidth: 1424, innerHeight: 760, devicePixelRatio: 2,
        screen: { x: 0, y: 25, width: 1512, height: 900 },
        // As the page has them: the density of the screen is the app's to apply.
        video: { x: 24, y: 56, width: 1280, height: 720 },
        controlsVisible: false,
        fullscreen: false,
        pointer: null,
      },
    });
  });

  test("the_report_sends_the_raw_media_session_metadata", () => {
    const session = { title: "Olivia Rodrigo - drivers license (Official Video)", artist: "OliviaRodrigoVEVO" };
    expect(reportOf({ session })).toMatchObject({ sessionTitle: session.title, sessionArtist: session.artist });
  });

  test("no_media_session_no_title", () => {
    const tab = page({ details: DETAILS, select: { h1: { textContent: "the cure" } } });
    tab.sandbox.navigator.mediaSession.metadata = null;
    expect(tab.load().report.makeReport({})).toMatchObject({ sessionTitle: null, sessionArtist: null, videoTitle: "the cure" });
  });

  test("an_ad_is_reported_not_skipped", () => {
    const report = reportOf({ select: AD, videos: [video({ currentTime: 3, duration: 15 })], session: { title: "Buy this", artist: "A shop" } });
    expect(report).toMatchObject({ ad: true, sessionTitle: "Buy this", videoTitle: "the cure", videoArtist: "Olivia Rodrigo", durationMs: 215_000, positionMs: 3_000 });
  });

  test("what_the_player_says_of_the_last_video_is_not_of_this_one", () => {
    const tab = page({ details: { ...DETAILS, videoId: "previous000", title: "drivers license" } });
    expect(tab.load().report.makeReport({})).toMatchObject({ videoId: "lineaext001", videoTitle: null, videoArtist: null, durationMs: 215_500 });
  });

  test("the_biggest_video_is_the_pages", () => {
    const report = reportOf({ videos: [video({ width: 640, height: 360 }), video({ x: 12, y: 24 }), video({ width: 479, height: 270 })] });
    expect(report.geometry.video).toEqual({ x: 12, y: 24, width: 1280, height: 720 });
  });

  test("youtubes_controls_are_there_until_the_player_hides_them", () => {
    const player = (...classes) => ({ ".html5-video-player": { classList: { contains: (name) => classes.includes(name) } } });
    expect(reportOf({ select: player() }).geometry.controlsVisible).toBe(true);
    expect(reportOf({ select: player("ytp-autohide") }).geometry.controlsVisible).toBe(false);
  });

  test("a_preview_on_youtubes_home_is_no_video_of_the_page", () => expect(reportOf({ url: "https://www.youtube.com/" })).toBeNull());

  test("youtube_music_goes_on_playing_on_a_page_with_no_video_in_its_address", () => {
    const report = reportOf({ url: MUSIC, videos: [video({ width: 0, height: 0 })] });
    expect(report).toMatchObject({ provider: "youtube-music", videoId: "lineaext001", geometry: null, positionMs: 42_250 });
    expect(reportOf({ url: MUSIC, details: null })).toBeNull();
  });

  test("a_live_one_has_no_length", () => {
    expect(reportOf({ videos: [video({ duration: Infinity })], details: { ...DETAILS, lengthSeconds: 0 } })).toMatchObject({ durationMs: null, ad: false });
  });

  test("the_report_never_carries_the_url_or_artwork", () => {
    const text = JSON.stringify(reportOf({ url: `${YOUTUBE}&list=secret`, session: { title: "t", artist: "a", artwork: [{ src: "https://i.ytimg.com/x.jpg" }] } }));
    expect(text).not.toContain("http");
    expect(text).not.toContain("secret");
  });

  test("a_page_that_forges_another_message_changes_nothing", async () => {
    const tab = page();
    tab.load();
    await tab.time.settle();
    tab.tell(DETAILS);
    tab.window.fire("message", { source: {}, data: { type: "LINEA_VIDEO_DETAILS", details: { ...DETAILS, title: "x" } } });
    tab.window.fire("message", { source: tab.window, data: { type: "OTHER", details: { ...DETAILS, title: "x" } } });
    expect(tab.sandbox.__linea.report.makeReport({}).videoTitle).toBe("the cure");
  });
});

describe("when it goes", () => {
  test("twice_a_second_and_never_two_at_once", async () => {
    let answer;
    const tab = page({ reply: () => new Promise((resolve) => (answer = resolve)) });
    tab.load();
    await tab.time.pass(1_400);
    expect(tab.sent).toHaveLength(1);
    // What was asked for meanwhile is one report, with what is there now.
    tab.videos[0].currentTime = 43.5;
    answer({});
    await tab.time.settle();
    expect(tab.reports().map((report) => report.positionMs)).toEqual([42_250, 43_500]);
    answer({});
    await tab.time.settle();
    expect(tab.sent).toHaveLength(2);
  });

  test("a_worker_that_never_answers_holds_nothing_for_long", async () => {
    const tab = page({ reply: () => new Promise(() => {}) });
    tab.load();
    await tab.time.pass(3_100);
    expect(tab.sent).toHaveLength(2);
  });

  test("a_window_that_moves_is_reported_at_once_and_for_some_frames", async () => {
    const tab = page();
    tab.load();
    await tab.time.pass(250);
    expect(tab.sent).toHaveLength(1);
    tab.window.screenX = 140;
    await tab.time.pass(200);
    expect(tab.reports()[1].geometry.screenX).toBe(140);
    expect(tab.sent.length).toBeGreaterThanOrEqual(8);
    const after = tab.sent.length;
    await tab.time.pass(40);
    expect(tab.sent).toHaveLength(after);
  });

  test("the_pointer_says_where_the_page_is_while_the_window_is_as_it_was", async () => {
    const tab = page();
    tab.load();
    const pointer = () => tab.sandbox.__linea.report.makeReport({}).geometry.pointer;
    const move = (over) => tab.window.fire("pointermove", { isTrusted: true, screenX: 700, screenY: 400, clientX: 200, clientY: 100, ...over });
    move({ isTrusted: false });
    expect(pointer()).toBeNull();
    await tab.time.pass(250);
    const before = tab.sent.length;
    move();
    expect(pointer()).toEqual({ x: 600, y: 350, clientX: 200, clientY: 100 });
    // The first is told at once; the ones after it go with the next report, as the page has not moved.
    await tab.time.pass(110);
    const first = tab.sent.length;
    expect(first).toBeGreaterThan(before);
    await tab.time.pass(300);
    const still = tab.sent.length;
    move({ screenX: 710, clientX: 210 });
    await tab.time.pass(110);
    expect(tab.sent.length - still).toBeLessThanOrEqual(1);
    // Its window goes elsewhere with it.
    tab.window.screenX = 300;
    expect(pointer()).toEqual({ x: 610, y: 350, clientX: 210, clientY: 100 });
    // Another size: something came or went at its side.
    tab.window.innerWidth = 1_000;
    expect(pointer()).toBeNull();
  });

  test("another_track_an_ad_and_a_pause_are_told_at_once", async () => {
    const session = { title: "the cure", artist: "OliviaRodrigoVEVO" };
    const tab = page({ session });
    tab.load();
    const told = async (change) => {
      await tab.time.pass(620);
      const before = tab.sent.length;
      change();
      await tab.time.pass(110);
      return tab.reports().slice(before)[0];
    };
    expect(await told(() => (session.title = "An ad"))).toMatchObject({ sessionTitle: "An ad" });
    expect(await told(() => (tab.videos[0].paused = true))).toMatchObject({ playing: false });
  });

  test("focus_visibility_full_screen_and_a_seek_are_told_at_once", async () => {
    const tab = page();
    tab.load();
    await tab.time.settle();
    for (const [from, type] of [["window", "blur"], ["window", "focus"], ["window", "resize"], ["document", "visibilitychange"], ["document", "fullscreenchange"], ["document", "seeked"]]) {
      await tab.time.pass(300);
      const before = tab.sent.length;
      tab[from].fire(type);
      await tab.time.settle();
      expect([type, tab.sent.length > before]).toEqual([type, true]);
    }
  });

  test("everything_stops_with_the_page_and_starts_again_if_the_browser_kept_it", async () => {
    const tab = page({ reply: () => ({ hideCaptions: true }) });
    tab.load();
    await tab.time.settle();
    tab.window.fire("pagehide");
    await tab.time.settle();
    expect([tab.time.due.size, tab.added.size, tab.document.listeners.length]).toEqual([0, 0, 0]);
    expect(tab.window.listeners.map(([type]) => type)).toEqual(["pagehide", "pageshow"]);
    const before = tab.sent.length;
    tab.window.fire("pageshow");
    await tab.time.pass(600);
    expect(tab.sent.length).toBe(before + 2);
    // The first showing of a page is one too: nothing runs twice.
    const running = tab.time.due.size;
    tab.window.fire("pageshow");
    expect(tab.time.due.size).toBe(running);
  });

  test("a_page_that_goes_says_so_and_nothing_after_it", async () => {
    const tab = page();
    tab.load();
    await tab.time.settle();
    const before = tab.sent.length;
    tab.window.fire("pagehide");
    tab.window.fire("pagehide");
    await tab.time.pass(2_000);
    expect(tab.sent.length).toBe(before + 1);
    expect(tab.sent.at(-1)).toMatchObject({ type: "LINEA_REPORT", report: { videoId: "lineaext001", pageVisible: false, windowFocused: false, geometry: null, left: true } });
  });

  test("a_video_left_for_a_page_with_none_is_said_once_and_at_once", async () => {
    const tab = page();
    tab.load();
    await tab.time.pass(200);
    const before = tab.sent.length;
    tab.goTo("https://www.youtube.com/");
    await tab.time.pass(150);
    expect(tab.sent.length).toBe(before + 1);
    expect(tab.sent.at(-1)).toMatchObject({ report: { videoId: "lineaext001", pageVisible: false, windowFocused: false, geometry: null, left: true, positionAtMs: 1_800_000_000_300 } });
    await tab.time.pass(2_000);
    expect(tab.sent.length).toBe(before + 1);
    // And back.
    tab.goTo(YOUTUBE);
    await tab.time.pass(150);
    expect(tab.sent.at(-1).report.left).toBeUndefined();
  });

  test("a_page_whose_player_is_gone_for_a_moment_was_not_left", async () => {
    const tab = page();
    tab.load();
    await tab.time.settle();
    const before = tab.sent.length;
    const [gone] = tab.videos.splice(0);
    await tab.time.pass(1_000);
    expect(tab.sent.length).toBe(before);
    tab.videos.push(gone);
    await tab.time.pass(1_000);
    expect(tab.reports().slice(before).some((report) => report.left)).toBe(false);
  });

  test("injected_again_the_newest_takes_the_place", async () => {
    const tab = page();
    tab.load();
    await tab.time.settle();
    const [timers, listeners] = [tab.time.due.size, tab.window.listeners.length];
    tab.load();
    await tab.time.settle();
    expect([tab.time.due.size, tab.window.listeners.length, tab.storage.onChanged.listeners.size]).toEqual([timers, listeners, 2]);
  });

  test("left_behind_by_an_update_it_stops_by_itself", async () => {
    const tab = page();
    tab.load();
    await tab.time.settle();
    tab.sandbox.chrome.runtime.id = undefined;
    await tab.time.pass(600);
    expect([tab.time.due.size, tab.window.listeners.length, tab.sent.length]).toEqual([0, 0, 1]);
  });
});

describe("the person's consent", () => {
  /** What the scripts looked at: the page's videos, its player, its session. */
  const watched = (options) => {
    const looks = [];
    const tab = page({ details: DETAILS, ...options });
    const { querySelector, querySelectorAll } = tab.document;
    Object.assign(tab.document, { querySelector: (s) => (looks.push(s), querySelector(s)), querySelectorAll: (s) => (looks.push(s), querySelectorAll(s)) });
    return { ...tab, looks };
  };

  test("without_it_nothing_of_the_page_is_read_and_nothing_is_said", async () => {
    for (const consent of [{}, { consent: 0 }, { consent: 99 }]) {
      const tab = watched({ consent });
      tab.load();
      for (const type of ["pageshow", "focus", "pointermove", "pagehide", "pageshow"]) tab.window.fire(type, { isTrusted: true });
      await tab.time.pass(3_000);
      expect([tab.looks, tab.sent, tab.time.due.size, tab.window.listeners.length, tab.document.listeners.length, tab.storage.onChanged.listeners.size]).toEqual([[], [], 0, 0, 0, 0]);
    }
  });

  test("taken_back_everything_stops_at_once_in_both_worlds", async () => {
    const tab = watched({ reply: () => ({ hideCaptions: true }) });
    tab.load(PAGE_WORLD);
    tab.load();
    await tab.time.pass(600);
    expect([tab.added.size, tab.sent.length > 0]).toEqual([1, true]);
    await tab.storage.local.remove("consent");
    // The page's world is told by the page's own way.
    expect(tab.posted.at(-1)).toEqual({ data: { type: "LINEA_LEAVE" }, origin: "https://www.youtube.com" });
    tab.window.fire("message", { source: {}, data: { type: "LINEA_LEAVE" } });
    expect(tab.time.due.size).toBeGreaterThan(0);
    tab.window.fire("message", { source: tab.window, data: { type: "LINEA_LEAVE" } });
    const [looks, sent, posted] = [tab.looks.length, tab.sent.length, tab.posted.length];
    await tab.time.pass(3_000);
    expect([tab.looks.length, tab.sent.length, tab.posted.length, tab.added.size, tab.time.due.size, tab.window.listeners.length]).toEqual([looks, sent, posted, 0, 0, 0]);
  });

  test("taken_back_amid_a_report_the_captions_stay", async () => {
    let answer;
    const tab = page({ reply: () => new Promise((resolve) => (answer = resolve)) });
    tab.load();
    await tab.time.settle();
    await tab.storage.local.remove("consent");
    answer({ hideCaptions: true });
    await tab.time.settle();
    expect(tab.added.size).toBe(0);
  });

  test("a_page_the_browser_kept_does_not_go_on_with_one_taken_back_meanwhile", async () => {
    const tab = watched({});
    tab.load();
    await tab.time.settle();
    tab.window.fire("pagehide");
    // Asleep, it hears nothing.
    delete tab.storage.local.all.consent;
    const looks = tab.looks.length;
    tab.window.fire("pageshow");
    await tab.time.pass(3_000);
    expect([tab.looks.length, tab.time.due.size, tab.posted.at(-1).data.type]).toEqual([looks, 0, "LINEA_LEAVE"]);
  });

  test("given_again_it_starts_again", async () => {
    const tab = page();
    tab.load();
    await tab.time.settle();
    await tab.storage.local.remove("consent");
    const before = tab.sent.length;
    await tab.storage.local.set(AGREED);
    tab.load();
    await tab.time.pass(600);
    expect(tab.sent.length).toBe(before + 2);
  });
});

describe("youtube's captions", () => {
  test("captions_follow_only_the_reply", async () => {
    let reply = { hideCaptions: true };
    const tab = page({ reply: () => (reply instanceof Error ? Promise.reject(reply) : reply) });
    const { STYLE_ID } = tab.load().captions;
    const hidden = async (next) => {
      reply = next;
      await tab.time.pass(500);
      return tab.added.get(STYLE_ID)?.textContent.includes(".ytp-caption-window-container") ?? false;
    };
    expect(await hidden({ hideCaptions: true })).toBe(true);
    expect(await hidden({ hideCaptions: false })).toBe(false);
    for (const gone of [null, new Error("no worker"), undefined]) {
      expect(await hidden({ hideCaptions: true })).toBe(true);
      expect(await hidden(gone)).toBe(false);
    }
    expect(await hidden({ hideCaptions: true })).toBe(true);
    tab.goTo("https://www.youtube.com/");
    expect(await hidden({ hideCaptions: true })).toBe(false);
  });

  test("the_persons_choice_goes_in_the_report", async () => {
    const tab = page({ kept: { hideCaptions: false } });
    tab.load();
    await tab.time.pass(500);
    expect(tab.reports().at(-1).hideCaptionsPref).toBe(false);
    tab.storage.onChanged.fire({ hideCaptions: { newValue: true } }, "sync");
    await tab.time.pass(500);
    expect(tab.reports().at(-1).hideCaptionsPref).toBe(true);
  });
});

describe("the page's own world", () => {
  const player = (details) => ({ "#movie_player": { getPlayerResponse: () => (details ? { videoDetails: details, streamingData: { url: "secret" } } : null) } });
  const said = (tab) => tab.posted.at(-1).data.details;

  test("it_says_what_the_player_has_now_and_nothing_else", async () => {
    const tab = page({ select: player({ videoId: "lineaext001", title: "the cure", author: "Olivia Rodrigo", lengthSeconds: "215", keywords: ["x"] }) });
    tab.sandbox.ytInitialPlayerResponse = { videoDetails: { videoId: "previous000" } };
    tab.load(PAGE_WORLD);
    expect(tab.posted[0]).toEqual({ data: { type: "LINEA_VIDEO_DETAILS", details: DETAILS }, origin: "https://www.youtube.com" });
  });

  test("a_page_with_no_player_yet_is_looked_at_again_and_only_a_change_is_said", async () => {
    const select = {};
    const tab = page({ select });
    tab.load(PAGE_WORLD);
    expect(said(tab)).toBeNull();
    await tab.time.pass(500);
    expect(tab.posted).toHaveLength(1);
    Object.assign(select, player(DETAILS));
    await tab.time.pass(100);
    expect(said(tab)).toEqual(DETAILS);
    await tab.time.pass(500);
    expect(tab.posted).toHaveLength(2);
  });

  const ask = (tab) => tab.window.fire("message", { source: tab.window, data: { type: "LINEA_ASK" } });

  test("who_asks_is_answered_though_nothing_changed", () => {
    const tab = page({ select: player(DETAILS) });
    tab.load(PAGE_WORLD);
    ask(tab);
    expect(tab.posted).toHaveLength(2);
  });

  test("with_nobody_asking_any_more_it_rests_until_somebody_does", async () => {
    const tab = page({ select: player(DETAILS) });
    tab.load(PAGE_WORLD);
    await tab.time.pass(2_900);
    expect(tab.time.due.size).toBe(1);
    await tab.time.pass(300);
    expect(tab.time.due.size).toBe(0);
    ask(tab);
    expect([tab.time.due.size, tab.posted.length]).toEqual([1, 2]);
  });

  test("the_extensions_script_asks_often_enough", async () => {
    const tab = page();
    tab.load();
    await tab.time.pass(5_000);
    const asked = tab.posted.filter(({ data }) => data.type === "LINEA_ASK");
    expect(asked.length).toBeGreaterThanOrEqual(5);
    expect(asked[0].origin).toBe("https://www.youtube.com");
  });

  test("the_page_world_never_patches_fetch", () => {
    const tab = page();
    const own = { fetch: () => {}, XMLHttpRequest: class { open() {} } };
    const { open } = own.XMLHttpRequest.prototype;
    Object.assign(tab.sandbox, own);
    tab.load(PAGE_WORLD);
    expect(tab.sandbox.fetch).toBe(own.fetch);
    expect(tab.sandbox.XMLHttpRequest.prototype.open).toBe(open);
    expect(tab.window.listeners.map(([type]) => type)).toEqual(["message"]);
  });

  test("injected_again_only_the_newest_speaks", async () => {
    const tab = page();
    tab.load(PAGE_WORLD);
    tab.load(PAGE_WORLD);
    expect(tab.time.due.size).toBe(1);
  });
});
