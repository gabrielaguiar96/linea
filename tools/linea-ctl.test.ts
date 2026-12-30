import { afterEach, describe, expect, test } from "bun:test";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { isAbsolute, join, resolve } from "node:path";
import { buildRequest, run } from "./linea-ctl";

describe("buildRequest", () => {
  test("state", () => {
    expect(buildRequest(["state"])).toEqual({ method: "GET", path: "/__linea_control/state" });
  });

  test("fake with a track", () => {
    expect(buildRequest(["fake", "--title", "the cure", "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "60000"])).toEqual({
      method: "POST",
      path: "/__linea_control/fake-source",
      body: { title: "the cure", artist: "Olivia Rodrigo", durationMs: 214000, positionMs: 60000, playing: true },
    });
  });

  test("fake paused and fake --clear", () => {
    expect(buildRequest(["fake", "--title", "t", "--artist", "a", "--duration", "1000", "--position", "0", "--paused"]).body).toMatchObject({ playing: false });
    expect(buildRequest(["fake", "--clear"])).toEqual({ method: "POST", path: "/__linea_control/fake-source", body: null });
  });

  test("fake --audio sends the file's absolute path for the sync", () => {
    const body = buildRequest(["fake", "--title", "t", "--artist", "a", "--duration", "44000", "--position", "0", "--audio", "tests/media/fixtures/sync-fixture.m4a"]).body;
    expect(body).toMatchObject({ audio: resolve("tests/media/fixtures/sync-fixture.m4a") });
    expect(isAbsolute((body as { audio: string }).audio)).toBe(true);
    expect(buildRequest(["fake", "--title", "t", "--artist", "a", "--duration", "1000", "--position", "0"]).body).not.toHaveProperty("audio");
    expect(() => buildRequest(["fake", "--title", "t", "--artist", "a", "--duration", "1000", "--position", "0", "--audio"])).toThrow();
  });

  test("actions", () => {
    expect(buildRequest(["action", "pause"]).body).toEqual({ action: "pause" });
    expect(buildRequest(["action", "seek", "5000"]).body).toEqual({ action: "seek", positionMs: 5000 });
    expect(buildRequest(["volume", "40"])).toMatchObject({ path: "/__linea_control/volume", body: { percent: 40 } });
    expect(() => buildRequest(["volume", "loud"])).toThrow();
    const asked = ["fake", "--title", "t", "--artist", "a", "--duration", "1", "--position", "0", "--volume", "48", "--asks"];
    expect(buildRequest([...asked, "allow"]).body).toMatchObject({ volume: 48, asks: true });
    expect(buildRequest([...asked, "deny"]).body).toMatchObject({ asks: false });
    expect(() => buildRequest([...asked, "maybe"])).toThrow();
    expect(buildRequest(["action", "next"]).body).toEqual({ action: "next" });
    expect(buildRequest(["action", "previous"]).body).toEqual({ action: "previous" });
  });

  test("window and click", () => {
    expect(buildRequest(["window"])).toEqual({ method: "GET", path: "/__linea_control/window" });
    expect(buildRequest(["window", "--size", "420x640"])).toEqual({ method: "POST", path: "/__linea_control/window", body: { width: 420, height: 640 } });
    expect(() => buildRequest(["window", "--size", "big"])).toThrow();
    expect(buildRequest(["click", "[data-action=playPause]"])).toEqual({ method: "POST", path: "/__linea_control/click", body: { selector: "[data-action=playPause]" } });
    expect(() => buildRequest(["click"])).toThrow();
    expect(buildRequest(["eval", "window.innerWidth"]).body).toEqual({ expression: "window.innerWidth" });
  });

  test("captions names the video, the language and the file, wherever the app runs", () => {
    expect(buildRequest(["captions", "lineaextcc1", "en", "x.json3"])).toEqual({ method: "POST", path: "/__linea_control/captions", body: { videoId: "lineaextcc1", lang: "en", file: resolve("x.json3") } });
    expect(() => buildRequest(["captions", "lineaextcc1", "en"])).toThrow();
  });

  test("aux turns the lines under the lyrics on and off", () => {
    expect(buildRequest(["aux", "--romanize", "off"])).toEqual({ method: "POST", path: "/__linea_control/aux", body: { romanize: false } });
    expect(buildRequest(["aux", "--romanize", "on"]).body).toEqual({ romanize: true });
    expect(() => buildRequest(["aux"])).toThrow();
    expect(() => buildRequest(["aux", "--romanize", "maybe"])).toThrow();
  });

  test("extension report sends the file as it is", async () => {
    const file = join(mkdtempSync(join(tmpdir(), "linea-ctl-")), "report.json");
    await Bun.write(file, JSON.stringify({ v: 1, tabId: 7 }));
    expect(buildRequest(["extension", "report", file])).toEqual({ method: "POST", path: "/__linea_control/extension/report", body: { v: 1, tabId: 7 } });
    expect(() => buildRequest(["extension", "report"])).toThrow();
    expect(() => buildRequest(["extension"])).toThrow();
  });

  test("window --drag resizes with the button held", () => {
    expect(buildRequest(["window", "--drag", "1100x480"])).toEqual({ method: "POST", path: "/__linea_control/window", body: { drag: { width: 1100, height: 480 } } });
    expect(() => buildRequest(["window", "--drag", "wide"])).toThrow();
    expect(() => buildRequest(["window", "--drag"])).toThrow();
  });

  test("hold makes the next resize wait, and lets it go", () => {
    const path = "/__linea_control/hold";
    expect(buildRequest(["hold"])).toEqual({ method: "GET", path });
    expect(buildRequest(["hold", "--before"])).toEqual({ method: "POST", path, body: "before" });
    expect(buildRequest(["hold", "--after"])).toEqual({ method: "POST", path, body: "after" });
    expect(buildRequest(["hold", "--refuse"])).toEqual({ method: "POST", path, body: "refuse" });
    expect(buildRequest(["hold", "--end"])).toEqual({ method: "POST", path, body: null });
    for (const wrong of [["--during"], ["--before", "--after"], ["--before", "--now"], ["--after", "5"]]) expect(() => buildRequest(["hold", ...wrong])).toThrow();
  });

  test("window --at moves the window", () => {
    expect(buildRequest(["window", "--at", "700,300"])).toEqual({ method: "POST", path: "/__linea_control/window", body: { at: { x: 700, y: 300 } } });
    expect(buildRequest(["window", "--at", "-40,0"]).body).toEqual({ at: { x: -40, y: 0 } });
    expect(() => buildRequest(["window", "--at", "right"])).toThrow();
  });

  test("window --under asks whose a point of the window is", () => {
    expect(buildRequest(["window", "--under", "400,20"])).toEqual({ method: "POST", path: "/__linea_control/window", body: { under: { x: 400, y: 20 } } });
    expect(() => buildRequest(["window", "--under", "top"])).toThrow();
  });
  test("window --hide goes through the close button's path, and --show through the tray's", () => {
    expect(buildRequest(["window", "--hide"])).toEqual({ method: "POST", path: "/__linea_control/window", body: { hide: true } });
    expect(buildRequest(["window", "--show"]).body).toEqual({ hide: false });
  });

  test("window --minimize asks the OS to minimize it", () => {
    expect(buildRequest(["window", "--minimize"])).toEqual({ method: "POST", path: "/__linea_control/window", body: { minimize: true } });
  });

  test("player search, open and leave; no key any more", () => {
    expect(buildRequest(["player", "search", "linea", "player"])).toEqual({ method: "POST", path: "/__linea_control/player/search", body: { query: "linea player" } });
    expect(() => buildRequest(["player", "search"])).toThrow();
    expect(buildRequest(["player", "open"])).toEqual({ method: "POST", path: "/__linea_control/player/mode", body: { open: true } });
    expect(buildRequest(["player", "leave"])).toEqual({ method: "POST", path: "/__linea_control/player/mode", body: { open: false } });
    expect(() => buildRequest(["player", "key", "--clear"])).toThrow();
  });

  test("player add sends a search result, as the page does", () => {
    const add = ["player", "add", "--id", "lineaplay01", "--title", "Linea player one", "--channel", "Linea E2E", "--duration", "20000"];
    const result = { videoId: "lineaplay01", title: "Linea player one", channel: "Linea E2E", durationMs: 20000, thumbnailUrl: null, kind: "video" };
    expect(buildRequest(add)).toEqual({ method: "POST", path: "/__linea_control/player/add", body: { result, next: false, play: false } });
    expect(buildRequest([...add, "--next"]).body).toEqual({ result, next: true, play: false });
    // A thumbnail, as a search result carries it (the queue's card shows it).
    const thumbnail = "https://i.ytimg.com/vi/lineaplay01/hqdefault.jpg";
    expect(buildRequest([...add, "--thumbnail", thumbnail]).body).toEqual({ result: { ...result, thumbnailUrl: thumbnail }, next: false, play: false });
    // A song, as YouTube Music marks its art tracks.
    expect(buildRequest([...add, "--song"]).body).toEqual({ result: { ...result, kind: "song" }, next: false, play: false });
    // With its other recording: a song's clip, or a clip's song.
    const pair = { videoId: "lineaplong1", durationMs: 120000, thumbnailUrl: null };
    expect(buildRequest([...add, "--pair", "lineaplong1", "--pair-duration", "120000"]).body).toMatchObject({ result: { ...result, pair: { ...pair, kind: "song" } } });
    expect(buildRequest([...add, "--song", "--pair", "lineaplong1", "--pair-duration", "120000"]).body).toMatchObject({ result: { kind: "song", pair: { ...pair, kind: "video" } } });
    expect(() => buildRequest(["player", "add", "--id", "lineaplay01"])).toThrow();
    expect(() => buildRequest([...add.slice(0, -1), "twenty"])).toThrow();
  });

  test("player choose sends the search result the regular window chose", () => {
    const choose = ["player", "choose", "--id", "lineaplay02", "--title", "Linea player two", "--channel", "Linea E2E", "--duration", "20000"];
    const result = { videoId: "lineaplay02", title: "Linea player two", channel: "Linea E2E", durationMs: 20000, thumbnailUrl: null, kind: "video" };
    expect(buildRequest(choose)).toEqual({ method: "POST", path: "/__linea_control/player/choose", body: { result } });
    expect(() => buildRequest(["player", "choose", "--id", "lineaplay02"])).toThrow();
  });

  test("player play, remove, move and clear are queue ops", () => {
    const queue = (body: unknown) => ({ method: "POST" as const, path: "/__linea_control/player/queue", body });
    expect(buildRequest(["player", "play", "0"])).toEqual(queue({ op: "play", index: 0 }));
    expect(buildRequest(["player", "remove", "2"])).toEqual(queue({ op: "remove", index: 2 }));
    expect(buildRequest(["player", "move", "0", "1"])).toEqual(queue({ op: "move", from: 0, to: 1 }));
    expect(buildRequest(["player", "clear"])).toEqual(queue({ op: "clear" }));
    expect(() => buildRequest(["player", "play"])).toThrow();
    expect(() => buildRequest(["player", "move", "0"])).toThrow();
    expect(() => buildRequest(["player", "dance"])).toThrow();
  });

  test("player audio sends the file's absolute path for that video", () => {
    expect(buildRequest(["player", "audio", "lineasyncfx", "tests/media/fixtures/sync-fixture.m4a"])).toEqual({
      method: "POST",
      path: "/__linea_control/player/audio",
      body: { videoId: "lineasyncfx", file: resolve("tests/media/fixtures/sync-fixture.m4a") },
    });
    expect(() => buildRequest(["player", "audio", "lineasyncfx"])).toThrow();
  });

  test("player look asks the page and says so when it has no video", async () => {
    const asked: string[] = [];
    let value: object | null = { box: [582, 327], frames: 3 };
    const server = Bun.serve({ port: 0, fetch: async (req) => (asked.push(`${new URL(req.url).pathname} ${((await req.json()) as { expression: string }).expression.includes("movie_player")}`), Response.json({ value, at: { x: 1 }, kept: "secret", audible: true })) });
    const seen = { box: [582, 327], frames: 3, at: { x: 1 }, audible: true };
    expect(await run(["player", "look"], { port: server.port! })).toEqual({ code: 0, output: [seen, seen] });
    expect(asked).toEqual(Array(2).fill("/__linea_control/player/page true"));
    value = null;
    expect((await run(["player", "look"], { port: server.port! })).code).toBe(1);
    server.stop(true);
  });

  test("player page sends the whole expression", () => {
    expect(buildRequest(["player", "crash"])).toEqual({ method: "POST", path: "/__linea_control/player/crash", body: null });
    expect(buildRequest(["player", "autoplay", "off"])).toEqual({ method: "POST", path: "/__linea_control/player/autoplay", body: { on: false } });
    expect(() => buildRequest(["player", "autoplay"])).toThrow("on or off");
    expect(buildRequest(["player", "rate", "lineaplay01", "dislike"])).toEqual({ method: "POST", path: "/__linea_control/player/rate", body: { videoId: "lineaplay01", button: "dislike" } });
    for (const odd of [["like"], ["lineaplay01"], ["lineaplay01", "love"]]) expect(() => buildRequest(["player", "rate", ...odd])).toThrow("like or dislike");
    expect(buildRequest(["home"])).toEqual({ method: "GET", path: "/__linea_control/home" });
    expect(buildRequest(["player", "page", "1", "+", "1"])).toEqual({ method: "POST", path: "/__linea_control/player/page", body: { expression: "1 + 1" } });
    expect(() => buildRequest(["player", "page"])).toThrow();
    expect(buildRequest(["player", "sheet", "1", "+", "1"])).toEqual({ method: "POST", path: "/__linea_control/player/sheet", body: { expression: "1 + 1" } });
    expect(() => buildRequest(["player", "sheet"])).toThrow();
  });

  test("dom", () => {
    expect(buildRequest(["dom"])).toEqual({ method: "GET", path: "/__linea_control/dom" });
  });

  test("update and quit", () => {
    expect(buildRequest(["update"])).toEqual({ method: "GET", path: "/__linea_control/update" });
    for (const asked of ["check", "restart", "open"]) expect(buildRequest(["update", asked])).toEqual({ method: "POST", path: `/__linea_control/update/${asked}` });
    expect(buildRequest(["quit"])).toEqual({ method: "POST", path: "/__linea_control/quit" });
    expect(buildRequest(["quit", "--as-system"])).toEqual({ method: "POST", path: "/__linea_control/quit?as=system" });
    for (const wrong of [["update", "now"], ["update", "check", "now"], ["quit", "--now"]]) expect(() => buildRequest(wrong)).toThrow();
  });

  test("unknown command throws", () => {
    expect(() => buildRequest(["dance"])).toThrow();
    expect(() => buildRequest(["fake", "--title", "only title"])).toThrow();
  });
});

describe("run", () => {
  let server: ReturnType<typeof Bun.serve> | undefined;
  afterEach(() => server?.stop(true));

  const serve = (status: string, player = "idle") => {
    const seen: { method: string; path: string; body: string }[] = [];
    server = Bun.serve({
      port: 0,
      async fetch(req) {
        seen.push({ method: req.method, path: new URL(req.url).pathname, body: await req.text() });
        if (new URL(req.url).pathname.endsWith("/state")) return Response.json({ lyrics: { status }, player: { status: { status: player } }, browser: { attached: false } });
        return new Response(null, { status: 204 });
      },
    });
    return seen;
  };

  test("sends the request and prints the JSON reply", async () => {
    const seen = serve("found");
    const out = await run(["action", "seek", "5000"], { port: server!.port! });
    expect(out.code).toBe(0);
    expect(seen[0]).toEqual({ method: "POST", path: "/__linea_control/action", body: JSON.stringify({ action: "seek", positionMs: 5000 }) });
  });

  test("wait succeeds when the state is reached", async () => {
    serve("found");
    const out = await run(["wait", "--state", "found", "--timeout", "1000"], { port: server!.port! });
    expect(out.code).toBe(0);
  });

  test("wait exits 1 on timeout", async () => {
    serve("loading");
    const out = await run(["wait", "--state", "found", "--timeout", "300"], { port: server!.port! });
    expect(out.code).toBe(1);
  });

  test("wait --attached follows the lyrics' place on the browser's video", async () => {
    serve("found");
    const wait = (to: string) => run(["wait", "--attached", to, "--timeout", "300"], { port: server!.port! });
    expect([(await wait("false")).code, (await wait("true")).code]).toEqual([0, 1]);
    expect(wait("maybe")).rejects.toThrow("--attached takes true or false");
  });

  test("wait --update follows what the app says of a new version", async () => {
    server = Bun.serve({ port: 0, fetch: (req) => (new URL(req.url).pathname === "/__linea_control/update" ? Response.json({ policy: "selfUpdate", status: "ready", version: "0.0.2" }) : new Response(null, { status: 404 })) });
    const out = await run(["wait", "--update", "ready", "--timeout", "1000"], { port: server.port! });
    expect(out).toEqual({ code: 0, output: { policy: "selfUpdate", status: "ready", version: "0.0.2" } });
    expect((await run(["wait", "--update", "idle", "--timeout", "300"], { port: server.port! })).code).toBe(1);
    await expect(run(["wait", "--update", "soon"], { port: server.port! })).rejects.toThrow();
  });

  test("wait --player follows the player's status", async () => {
    serve("found", "playing");
    expect((await run(["wait", "--player", "playing", "--timeout", "1000"], { port: server!.port! })).code).toBe(0);
    expect((await run(["wait", "--player", "paused", "--timeout", "300"], { port: server!.port! })).code).toBe(1);
    await expect(run(["wait", "--player", "dancing"], { port: server!.port! })).rejects.toThrow();
    await expect(run(["wait"], { port: server!.port! })).rejects.toThrow();
  });
});
