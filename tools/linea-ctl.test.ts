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

  const serve = (status: string) => {
    const seen: { method: string; path: string; body: string }[] = [];
    server = Bun.serve({
      port: 0,
      async fetch(req) {
        seen.push({ method: req.method, path: new URL(req.url).pathname, body: await req.text() });
        if (new URL(req.url).pathname.endsWith("/state")) return Response.json({ lyrics: { status } });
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
});
