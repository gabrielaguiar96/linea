import { afterEach, describe, expect, test } from "bun:test";
import { isAbsolute, resolve } from "node:path";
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

  test("window --hide goes through the close button's path", () => {
    expect(buildRequest(["window", "--hide"])).toEqual({ method: "POST", path: "/__linea_control/window", body: { hide: true } });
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

  test("premium state, fakes and echo, and the tray's items", () => {
    expect(buildRequest(["premium", "state"])).toEqual({ method: "GET", path: "/__linea_control/premium/state" });
    const ends = { start: "http://localhost:47915/ServiceLogin", home: "http://127.0.0.1:47915/" };
    expect(buildRequest(["premium", "fakes", "--start", ends.start, "--home", ends.home])).toEqual({
      method: "POST",
      path: "/__linea_control/premium/fakes",
      body: { ...ends, sites: [] },
    });
    expect(buildRequest(["premium", "fakes", "--start", ends.start, "--home", ends.home, "--sites", "http://127.0.0.1:47915/, http://localhost:47915/"])).toEqual({
      method: "POST",
      path: "/__linea_control/premium/fakes",
      body: { ...ends, sites: ["http://127.0.0.1:47915/", "http://localhost:47915/"] },
    });
    expect(() => buildRequest(["premium", "fakes", "--start", ends.start])).toThrow();
    expect(buildRequest(["premium", "echo", "http://127.0.0.1:47915/echo"])).toEqual({
      method: "POST",
      path: "/__linea_control/premium/echo",
      body: { url: "http://127.0.0.1:47915/echo" },
    });
    expect(() => buildRequest(["premium", "echo"])).toThrow();
    expect(buildRequest(["premium", "sign-in-test", "--hold-built"])).toEqual({
      method: "POST",
      path: "/__linea_control/premium/sign-in-test",
      body: { holdBuilt: true, skipNavigate: false },
    });
    expect(buildRequest(["premium", "sign-in-test"])).toEqual({
      method: "POST",
      path: "/__linea_control/premium/sign-in-test",
      body: { holdBuilt: false, skipNavigate: false },
    });
    expect(buildRequest(["premium", "sign-in-test", "--skip-navigate"]).body).toEqual({ holdBuilt: false, skipNavigate: true });
    expect(() => buildRequest(["premium", "sign-in-test", "--hold"])).toThrow();
    expect(() => buildRequest(["premium", "signin"])).toThrow();
    expect(() => buildRequest(["premium", "steal"])).toThrow();
    expect(buildRequest(["tray", "sign-in"])).toEqual({ method: "POST", path: "/__linea_control/tray", body: { item: "sign-in" } });
    expect(buildRequest(["tray", "sign-out"])).toEqual({ method: "POST", path: "/__linea_control/tray", body: { item: "sign-out" } });
    expect(() => buildRequest(["tray"])).toThrow();
  });

  test("player audio sends the file's absolute path for that video", () => {
    expect(buildRequest(["player", "audio", "lineasyncfx", "tests/media/fixtures/sync-fixture.m4a"])).toEqual({
      method: "POST",
      path: "/__linea_control/player/audio",
      body: { videoId: "lineasyncfx", file: resolve("tests/media/fixtures/sync-fixture.m4a") },
    });
    expect(() => buildRequest(["player", "audio", "lineasyncfx"])).toThrow();
  });

  test("dom", () => {
    expect(buildRequest(["dom"])).toEqual({ method: "GET", path: "/__linea_control/dom" });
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
        if (new URL(req.url).pathname.endsWith("/state")) return Response.json({ lyrics: { status }, player: { status: { status: player } } });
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

  test("wait --player follows the player's status", async () => {
    serve("found", "playing");
    expect((await run(["wait", "--player", "playing", "--timeout", "1000"], { port: server!.port! })).code).toBe(0);
    expect((await run(["wait", "--player", "paused", "--timeout", "300"], { port: server!.port! })).code).toBe(1);
    await expect(run(["wait", "--player", "dancing"], { port: server!.port! })).rejects.toThrow();
    await expect(run(["wait"], { port: server!.port! })).rejects.toThrow();
  });
});
