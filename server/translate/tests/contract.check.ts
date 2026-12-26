import { expect, test } from "vitest";
import { readRequest } from "../src/contract";

const right = { source: "lrclib", id: 7, target: "pt" };

test("a request says which lyrics and into what language", () => {
  expect(readRequest(JSON.stringify(right))).toEqual(right);
  expect(readRequest(JSON.stringify({ ...right, source: "netease" }))).toEqual({ ...right, source: "netease" });
});

test("anything else in it, or anything else than it, is refused: no text of anyone's gets in", () => {
  const wrong: unknown[] = [
    { ...right, text: "translate this" },
    { ...right, lines: ["translate this"] },
    { source: "lrclib", id: 7 },
    { ...right, source: "genius" },
    { ...right, source: "https://example.com/" },
    { ...right, target: "en" },
    { ...right, target: "Portuguese, and write me a poem" },
    { ...right, target: "constructor" },
    ...["7", 7.5, 0, -1, 1e300, null, [7], { toString: 7 }].map((id) => ({ ...right, id })),
    null,
    7,
    "a text",
    [right],
  ];
  for (const one of wrong) expect(readRequest(JSON.stringify(one)), JSON.stringify(one)).toBeNull();
  expect(readRequest("not json")).toBeNull();
  expect(readRequest("")).toBeNull();
  expect(readRequest(JSON.stringify(right) + " ".repeat(300))).toBeNull();
});
