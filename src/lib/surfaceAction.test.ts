import { expect, test } from "bun:test";
import { toControl } from "./surfaceAction";

test("the button asks for the other of the two, and a play is a play whatever it shows", () => {
  expect(toControl({ kind: "playPause" }, true)).toEqual({ action: "pause" });
  expect(toControl({ kind: "playPause" }, false)).toEqual({ action: "play" });
  expect([true, false].map((playing) => toControl({ kind: "play" }, playing))).toEqual([{ action: "play" }, { action: "play" }]);
});
