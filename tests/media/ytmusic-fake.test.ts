// The fake YouTube Music alone: its page misbehaves with the times measured on the real one, and its server
// answers as the real one does.
import { afterAll, describe, expect, test } from "bun:test";
import { ACCOUNT_NAME, PAGE_CATALOG, startYtmusicFake } from "./ytmusic-fake";
import { openPage, type Page } from "./ytmusic-page";

/** The page with nothing of Linea's in it: what it does by itself. */
const bare = (options: Parameters<typeof openPage>[0] = {}) => openPage(options, false);
/** Every change of state from here on: how long after, which, and under which id. */
function record(page: Page) {
  const from = page.dom.now;
  const seen: [number, number, string][] = [];
  page.player.addEventListener("onStateChange", ((state: number) => seen.push([page.dom.now - from, state, page.player.getVideoData().video_id])) as never);
  return seen;
}
const load = (page: Page, id: string, startSeconds = 0) => page.eval(() => page.player.loadVideoById({ videoId: id, startSeconds }));

describe("the page by itself", () => {
  test("a_load_leaves_the_old_song_before_it_names_the_new_one", async () => {
    const page = await bare();
    load(page, "lineaplay01");
    await page.run(3_000, false);
    const seen = record(page);
    load(page, "lineaplay02");
    await page.run(1_000, false);
    expect(seen).toEqual([
      [45, 2, "lineaplay01"],
      [45, -1, "lineaplay01"],
      [60, 3, "lineaplay02"],
      [250, -1, "lineaplay02"],
      [250, 3, "lineaplay02"],
      [650, 1, "lineaplay02"],
    ]);
  });

  test("signed_in_it_goes_on_with_its_own_queue_and_one_stop_does_not_hold_it", async () => {
    const page = await bare({ signedIn: true, restoreAtMs: null });
    load(page, "lineaplay01", 19);
    await page.run(1_000, false);
    page.player.addEventListener("onStateChange", ((state: number) => state === 0 && page.player.stopVideo()) as never);
    const seen = record(page);
    await page.run(5_000, false);
    const end = seen.find(([, state]) => state === 0)![0];
    // Its stop is told inside the end: the tail starts at the page's own song.
    const own = seen.filter(([, , id]) => id === "pagelast001").map(([at, state]) => [at - end, state]);
    expect(own).toEqual([[600, -1], [602, 3], [1_202, 1]]);
    expect(page.sounds.map((s) => s.videoId)).toEqual(["lineaplay01", "pagelast001"]);
  });

  test("signed_out_a_stop_holds_it_and_with_none_it_goes_on", async () => {
    for (const stops of [true, false]) {
      const page = await bare();
      load(page, "lineaplay01", 19);
      if (stops) page.player.addEventListener("onStateChange", ((state: number) => state === 0 && page.player.stopVideo()) as never);
      await page.run(6_000, false);
      expect(page.sounds.map((s) => s.videoId)).toEqual(stops ? ["lineaplay01"] : ["lineaplay01", "pagelast001"]);
    }
  });

  test("signed_in_it_puts_the_accounts_last_song_back_stopped", async () => {
    const page = await bare({ signedIn: true });
    load(page, "lineaplay01");
    await page.run(1_900, false);
    expect(page.player.getVideoData().video_id).toBe("lineaplay01");
    await page.run(5_000, false);
    expect([page.player.getVideoData().video_id, page.player.getPlayerState()]).toEqual(["pagelast001", -1]);
  });

  test("an_ad_has_a_clock_of_its_own_and_the_state_says_nothing_of_it", async () => {
    const page = await bare();
    const video = page.player.querySelector("video") as unknown as { currentTime: number };
    load(page, "lineaadbef1");
    await page.run(3_250, false);
    expect([page.player.classList.contains("ad-showing"), page.player.getPlayerState(), page.player.getCurrentTime()]).toEqual([true, -1, 0]);
    expect(video.currentTime).toBeCloseTo(3);
    load(page, "lineaadaft1", 9);
    const seen = record(page);
    await page.run(4_000, false);
    expect([page.player.classList.contains("ad-showing"), page.player.getPlayerState(), page.player.getCurrentTime()]).toEqual([true, 1, 10]);
    expect(seen.some(([, state]) => state === 0)).toBe(false);
    await page.run(3_000, false);
    expect(seen.some(([, state]) => state === 0)).toBe(true);
  });

  test("two_ads_go_one_after_the_other_by_either_id", async () => {
    for (const adIds of ["song", "own"] as const) {
      const page = await bare({ adIds });
      load(page, "lineatwoads");
      const ids: string[] = [];
      for (let waited = 0; waited < 20_000 && page.player.getPlayerState() !== 1; waited += 250) {
        await page.run(250, false);
        if (page.player.classList.contains("ad-showing")) ids.push(page.player.getVideoData().video_id);
      }
      expect(new Set(ids).size).toBe(adIds === "song" ? 1 : 2);
      expect(ids.includes("lineatwoads")).toBe(adIds === "song");
      expect(page.sounds.map((s) => s.ad)).toEqual([true, false]);
    }
  });

  test("an_ad_held_back_is_there_and_silent_until_it_is_played", async () => {
    const page = await bare();
    page.window.ytmusicFake.adsHeld.push(true);
    load(page, "lineaadbef1");
    await page.run(5_000, false);
    expect(page.player.classList.contains("ad-showing")).toBe(true);
    expect(page.sounds).toEqual([]);
    page.eval(() => page.player.playVideo());
    expect(page.sounds.map((s) => s.ad)).toEqual([true]);
  });

  test("an_ad_of_the_pages_own_song_may_come_with_no_event_before_it", async () => {
    for (const adAtOnce of [false, true]) {
      const page = await bare({ adAtOnce });
      load(page, "lineaplay01");
      await page.run(2_000, false);
      const seen = record(page);
      page.window.ytmusicFake.pageLoads("lineaadbef1", true);
      while (!page.player.classList.contains("ad-showing")) await page.dom.advance(1);
      expect(seen.some(([, state]) => state === 3)).toBe(!adAtOnce);
    }
  });

  test("so_may_the_ad_of_a_load_with_no_word_of_the_song", async () => {
    for (const adsUnnamed of [false, true]) {
      const page = await bare({ adIds: "own", adAtOnce: true, adsUnnamed });
      const seen = record(page);
      load(page, "lineaadbef1");
      await page.run(1_000, false);
      expect(seen.map(([, state]) => state)).not.toContain(3);
      expect(page.player.getVideoData().video_id).not.toBe("lineaadbef1");
      expect(page.player.getPlayerResponse()?.videoDetails.videoId ?? null).toBe(adsUnnamed ? null : "lineaadbef1");
      await page.run(5_000, false);
      expect([page.player.getPlayerState(), page.player.getVideoData().video_id]).toEqual([1, "lineaadbef1"]);
    }
  });

  test("with_no_network_an_ad_stops_with_its_media_still_playing", async () => {
    const page = await bare();
    const video = page.player.querySelector("video") as any;
    load(page, "lineaadbef1");
    await page.run(2_000, false);
    page.network.down = true;
    await page.run(1_000, false);
    const at = video.currentTime;
    await page.run(9_000, false);
    expect([page.player.classList.contains("ad-showing"), video.paused, video.readyState, video.currentTime]).toEqual([true, false, 2, at]);
    page.network.down = false;
    await page.run(5_000, false);
    expect(page.player.getPlayerState()).toBe(1);
  });

  test("its_own_queue_may_be_another", async () => {
    const page = await bare({ signedIn: true, pageQueue: ["lineaadbef1"] });
    await page.run(3_000, false);
    expect(page.player.getVideoData().video_id).toBe("lineaadbef1");
  });

  test("two_visits_at_once_are_one_request_or_two_with_the_first_called_off_or_not", async () => {
    const home = (page: Page) => page.dom.root.querySelector("ytmusic-app")!.dispatchEvent(new page.window.CustomEvent("yt-navigate", { detail: { endpoint: { browseEndpoint: { browseId: "FEmusic_home" } } } }) as never);
    for (const [rushes, requests, failed] of [[null, 1, 0], ["both", 2, 0], ["abort", 2, 1]] as const) {
      for (const streams of [false, true]) {
        const page = await bare({ rushes, streams, homeMs: [1_500, 100] });
        const { fetch } = page.window;
        const ends: string[] = [];
        page.window.fetch = (...args: unknown[]) => {
          const answer = fetch(...args);
          answer.then(() => ends.push("came"), (error: Error) => ends.push(error.name));
          return answer;
        };
        home(page);
        home(page);
        await page.run(2_000, false);
        expect([page.requests.length, ends.filter((end) => end === "AbortError").length, ends.length]).toEqual([requests, failed, requests]);
        expect(page.requests[0].body).toEqual({ browseId: "FEmusic_home" });
        home(page);
        await page.run(500, false);
        expect(page.requests).toHaveLength(requests + 1);
      }
    }
  });

  test("what_an_error_is_may_come_after_it", async () => {
    const page = await bare({ errorLagMs: 100 });
    const errors: unknown[] = [];
    page.player.addEventListener("onError", ((code: number) => errors.push([code, page.player.getVideoData().errorCode, page.player.getPlayerResponse()])) as never);
    load(page, "lineagone01");
    await page.run(1_000, false);
    expect(errors).toEqual([[150, null, null]]);
    expect([page.player.getVideoData().errorCode, page.player.getPlayerResponse().playabilityStatus.status]).toEqual(["auth", "ERROR"]);
  });

  test("out_of_sight_it_plays_on_and_draws_nothing", async () => {
    const page = await bare();
    const frames = () => (page.player.querySelector("video") as any).getVideoPlaybackQuality().totalVideoFrames;
    load(page, "lineaplay01");
    await page.run(1_500, false);
    const [from, at] = [frames(), page.player.getCurrentTime()];
    expect(from).toBeGreaterThan(0);
    page.dom.hidden = true;
    await page.run(1_000, false);
    expect(frames()).toBe(from);
    expect(page.player.getCurrentTime()).toBeGreaterThan(at + 0.9);
    page.dom.hidden = false;
    expect(frames()).toBeGreaterThan(from);
  });

  test("it_asks_for_its_next_shelves_with_a_token_and_the_last_part_has_none", async () => {
    const page = await bare();
    const mark = () => page.dom.root.querySelector("yt-next-continuation") as any;
    await page.run(500, false);
    const tokens = [];
    while (mark()) {
      tokens.push(mark().data.continuation);
      page.window.ytmusicFake.goOn();
      await page.run(500, false);
    }
    expect(tokens).toEqual(["token-of-part-2", "token-of-part-3"]);
    expect(page.requests.map(({ path, body, token }) => [path, body, token])).toEqual(tokens.map((token) => ["/youtubei/v1/browse", {}, token]));
  });

  test("without_a_gesture_nothing_plays_until_something_has", async () => {
    const page = await bare();
    page.player.loadVideoById("lineaplay01");
    page.player.playVideo();
    await page.run(3_000, false);
    expect(page.player.getPlayerState()).toBe(-1);
    load(page, "lineaplay01");
    await page.run(3_000, false);
    page.player.loadVideoById("lineaplay02");
    await page.run(3_000, false);
    expect(page.sounds.map((s) => s.videoId)).toEqual(["lineaplay01", "lineaplay02"]);
  });

  test("bad_videos_look_alike_but_for_the_status", async () => {
    for (const [id, signedIn, status] of [["lineablock1", false, "UNPLAYABLE"], ["lineaprivat", false, "LOGIN_REQUIRED"], ["lineaprivat", true, "ERROR"], ["lineagone01", false, "ERROR"]] as const) {
      const page = await bare({ signedIn, restoreAtMs: null });
      const errors: number[] = [];
      page.player.addEventListener("onError", ((code: number) => errors.push(code)) as never);
      load(page, id);
      await page.run(1_000, false);
      expect(errors).toEqual([150]);
      expect(page.player.getPlayerState()).toBe(-1);
      expect(page.player.getVideoData().errorCode).toBe("auth");
      expect(page.player.getPlayerResponse().playabilityStatus.status).toBe(status);
    }
  });

  test("the_anti_bot_screen_hits_every_video", async () => {
    const page = await bare({ antiBot: true });
    load(page, "lineaplay01");
    await page.run(1_000, false);
    expect(page.player.getPlayerResponse().playabilityStatus.status).toBe("LOGIN_REQUIRED");
    expect(page.sounds).toEqual([]);
  });
});

describe("its server", () => {
  const fake = startYtmusicFake(0, { silentMs: 600 });
  afterAll(() => fake.stop());
  const cookie = "fake-account=1";
  const post = (path: string, body: unknown, headers: Record<string, string> = {}, signal?: AbortSignal) => fetch(fake.url + path, { method: "POST", body: JSON.stringify(body), headers, signal });
  const open = (headers: Record<string, string> = {}) => fetch(fake.url, { headers }).then((r) => r.text());
  const homeOf = (answer: any) => answer.contents.singleColumnBrowseResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer.contents;

  test("the_page_has_its_home_in_it_and_the_accounts_only_with_the_cookie", async () => {
    expect(await open()).toContain('"signedIn":false');
    const own = await open({ cookie });
    expect(own).toContain('"signedIn":true');
    expect(own).toContain("Ouça de novo");
    expect(own).toContain(ACCOUNT_NAME);
  });

  test("the_home_answers_and_the_accounts_not_in_the_first_moments", async () => {
    const signedOut = await (await post("/youtubei/v1/browse", { browseId: "FEmusic_home" })).json();
    expect(homeOf(signedOut)).toHaveLength(3);
    await open({ cookie });
    const early = post("/youtubei/v1/browse", { browseId: "FEmusic_home" }, { cookie }, AbortSignal.timeout(300));
    await expect(early).rejects.toThrow();
    await Bun.sleep(400);
    const own = await (await post("/youtubei/v1/browse", { browseId: "FEmusic_home" }, { cookie })).json();
    expect(homeOf(own)).toHaveLength(5);
    expect(JSON.stringify(own.responseContext)).toContain('"logged_in","value":"1"');
    expect(fake.calls().filter((call) => call.endpoint === "browse").map((call) => call.signedIn)).toEqual([false, true, true]);
  });

  test("lists_and_radios_have_their_songs_and_an_unknown_one_none", async () => {
    const songs = async (playlistId: string) => {
      const answer = await (await post("/youtubei/v1/next", { playlistId })).json();
      const queue = answer.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs[0].tabRenderer.content.musicQueueRenderer;
      return queue.content?.playlistPanelRenderer.contents.map((entry: any) => entry.playlistPanelVideoRenderer.videoId);
    };
    for (const list of PAGE_CATALOG.lists) expect(await songs(list.id)).toEqual(list.videoIds);
    expect((await songs("RDAMVMlineasong01"))[0]).toBe("lineasong01");
    expect(await songs("PLnot-a-list")).toBeUndefined();
  });

  test("a_rating_is_the_accounts_and_of_one_video_and_a_refused_change_is_not_made", async () => {
    await open({ cookie });
    await Bun.sleep(700); // past its first moments
    const rated = async (videoId: string, headers = { cookie }) => {
      const answer = await (await post("/youtubei/v1/next", { videoId }, headers)).json();
      return answer.playerOverlays.playerOverlayRenderer.actions[0].likeButtonRenderer;
    };
    const rate = (what: string, headers: Record<string, string> = { cookie }) => post(`/youtubei/v1/like/${what}`, { target: { videoId: "lineasong02" } }, headers).then((r) => r.json());
    expect(await rated("lineasong02")).toMatchObject({ target: { videoId: "lineasong02" }, likeStatus: "INDIFFERENT", likesAllowed: true });
    expect((await rate("dislike")).responseContext).toBeDefined();
    expect((await rated("lineasong02")).likeStatus).toBe("DISLIKE");
    expect((await rated("lineasong01")).likeStatus).toBe("INDIFFERENT");
    expect((await rated("lineasong02", {} as { cookie: string })).likeStatus).toBe("INDIFFERENT");
    expect((await rate("like", {})).error.code).toBe(401);
    fake.options.rateRefused = true;
    expect((await rate("like")).error.code).toBe(400);
    fake.options.rateRefused = false;
    expect(fake.ratings.get("lineasong02")).toBe("DISLIKE");
    await rate("removelike");
    expect(fake.ratings.size).toBe(0);
  });

  test("consent_and_sign_in_are_on_another_origin_and_come_back_with_a_cookie", async () => {
    fake.options.needsConsent = true;
    const asked = await fetch(fake.url, { redirect: "manual" });
    const inside = await fetch(fake.url, { redirect: "manual", headers: { cookie } });
    fake.options.needsConsent = false;
    expect(inside.status).toBe(200); // who has an account is not asked
    expect(asked.headers.get("location")).toBe(`${fake.url.replace("127.0.0.1", "localhost")}/consent`);
    for (const [path, name] of [["consent", "fake-consent=1"], ["signin", "fake-account=1"]]) {
      expect(await (await fetch(`${fake.url}/${path}`)).text()).toContain("<form");
      const done = await fetch(`${fake.url}/${path}`, { method: "POST", redirect: "manual" });
      const back = await fetch(done.headers.get("location")!, { redirect: "manual" });
      expect(back.headers.get("set-cookie")).toStartWith(name);
      expect(new URL(back.headers.get("location")!, fake.url).href).toBe(`${fake.url}/`);
      expect(new URL(back.url).origin).not.toBe(fake.url); // the cookie comes from a site of its own
    }
    for (const answer of ["yes", "no"]) await fetch(`${fake.url}/consent`, { method: "POST", body: new URLSearchParams({ answer }), redirect: "manual" });
    expect(fake.answered()).toEqual(["nothing", "yes", "no"]);
    fake.expire();
    expect(await open({ cookie })).toContain('"signedIn":false');
    await fetch(`${fake.url}/signin`, { method: "POST" });
    expect(await open({ cookie })).toContain('"signedIn":true');
  });

  test("the_end_of_one_sound_and_the_start_of_the_next_in_one_millisecond_may_arrive_in_any_order", async () => {
    const fake = startYtmusicFake(0);
    const says = (body: unknown) => fetch(`${fake.url}/fake/sound`, { method: "POST", body: JSON.stringify(body) });
    await says({ now: { videoId: "lineaadbef1", ad: true }, atMs: 1_000, nth: 1 });
    await says({ now: null, atMs: 1_000, nth: 0 });
    await says({ now: { videoId: "lineaadbef1", ad: false }, atMs: 6_000, nth: 2 });
    expect(fake.sounds()).toEqual([
      { videoId: "lineaadbef1", ad: true, fromMs: 1_000, toMs: 6_000 },
      { videoId: "lineaadbef1", ad: false, fromMs: 6_000, toMs: null },
    ]);
    fake.stop();
  });

  test("pictures_and_sounds", async () => {
    const picture = await fetch(`${fake.url}/yt3/lineasong01=w60-h60-l90-rj`);
    expect(picture.headers.get("content-type")).toBe("image/png");
    expect((await fetch(`${fake.url}/yt3/nothing=w60-h60-l90-rj`)).status).toBe(404);
    await post("/fake/sound", { now: { videoId: "lineaplay01", ad: false }, atMs: 1_000, nth: 0 });
    await post("/fake/sound", { now: null, atMs: 3_000, nth: 1 });
    expect(fake.sounds()).toMatchObject([{ videoId: "lineaplay01", ad: false }]);
    expect(fake.sounds()[0].toMs).not.toBeNull();
  });
});
