import { expect, test } from "bun:test";
import { newest } from "./newest";

test("an_answer_that_comes_after_something_newer_was_told_changes_nothing", async () => {
  const shown: string[] = [];
  const home = newest<string>((value) => void shown.push(value));
  const late = Promise.withResolvers<string>();
  const asked = home.asked(late.promise);
  home.told("the question");
  late.resolve("still loading");
  await asked;
  expect(shown).toEqual(["the question"]);
  // With nothing told meanwhile the answer is the newest; none, and what is there stays.
  await home.asked(Promise.resolve("the shelves"));
  await home.asked(Promise.reject(new Error("no answer")));
  expect(shown).toEqual(["the question", "the shelves"]);
});
