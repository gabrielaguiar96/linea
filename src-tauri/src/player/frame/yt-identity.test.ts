// The identity probe (yt-identity.js, control builds only) under a fake `window` and `document`: it
// answers only the parent page, from the parent origins, with what YouTube's frame was given.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SOURCE = readFileSync(join(import.meta.dir, "yt-identity.js"), "utf8");
const FRAME_ORIGIN = "http://localhost:41234";
const PARENTS = ["tauri://localhost", "http://localhost:5173"];
const EMBED = "https://www.youtube.com/embed/?enablejsapi=1&origin=http%3A%2F%2Flocalhost%3A41234&widget_referrer=https%3A%2F%2Fapp.linea.desktop";

type Listener = (event: { source: unknown; origin: string; data: unknown }) => void;

/** The probe in a frame whose `#player` is `player` (the IFrame API's iframe, or still the div). */
function boot(player: { tagName: string; src?: string } | null) {
  const listeners: Listener[] = [];
  const toParent: [unknown, string][] = [];
  const parent = { postMessage: (message: unknown, origin: string) => toParent.push([message, origin]) };
  const win = {
    parent,
    location: { origin: FRAME_ORIGIN },
    addEventListener: (type: string, listener: Listener) => type === "message" && listeners.push(listener),
  };
  const document = {
    documentElement: { dataset: { parentOrigins: PARENTS.join(" ") } },
    referrer: "",
    getElementById: (id: string) => (id === "player" ? player : null),
  };
  new Function("window", "document", SOURCE)(win, document);
  const fromParent = (data: unknown, origin = PARENTS[0], source: unknown = parent) => {
    for (const listener of listeners) listener({ source, origin, data });
  };
  return { toParent, fromParent };
}

describe("yt-identity.js", () => {
  test("it_answers_only_the_parent_with_what_the_youtube_frame_was_given", () => {
    const frame = boot({ tagName: "IFRAME", src: EMBED });
    const ask = { linea: 1, identity: true };
    frame.fromParent(ask, "https://evil.example");
    frame.fromParent(ask, PARENTS[0], { postMessage() {} });
    frame.fromParent({ linea: 1, command: { command: "play" } });
    expect(frame.toParent).toEqual([]);
    frame.fromParent(ask, PARENTS[1]);
    expect(frame.toParent).toEqual([[{ linea: 1, identity: { origin: FRAME_ORIGIN, referrer: "", playerSrc: EMBED } }, PARENTS[1]]]);
  });

  test("before_the_api_made_its_iframe_there_is_no_player_src", () => {
    const frame = boot({ tagName: "DIV" });
    frame.fromParent({ linea: 1, identity: true });
    expect(frame.toParent).toEqual([[{ linea: 1, identity: { origin: FRAME_ORIGIN, referrer: "", playerSrc: null } }, PARENTS[0]]]);
  });
});
