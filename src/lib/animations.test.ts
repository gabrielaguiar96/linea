import { afterEach, describe, expect, test } from "bun:test";
import { fadeAsSeen, letGo, letGoOnLeaving } from "./animations";

type Made = { effect: object | null; onfinish: (() => void) | null; cancelled: boolean };
const animation = () => {
  const made = { effect: {} as object | null, onfinish: (() => {}) as (() => void) | null, cancelled: false, cancel: () => void (made.cancelled = true) };
  return made;
};
const real = globalThis.Element;
afterEach(() => void (globalThis.Element = real));

describe("an animation let go", () => {
  test("ends_and_keeps_neither_an_element_nor_who_waited", () => {
    const one = animation();
    letGo(one as unknown as Animation);
    expect([one.cancelled, one.effect, one.onfinish]).toEqual([true, null, null]);
  });

  test("all_that_were_made_on_an_element_go_with_it_and_not_before", () => {
    const asked: unknown[] = [];
    class FakeElement {
      animate(...how: unknown[]) {
        asked.push([this, ...how]);
        return animation();
      }
    }
    globalThis.Element = FakeElement as unknown as typeof Element;
    const element = new FakeElement();
    const leave = letGoOnLeaving(element as unknown as Element);
    const made = [element.animate([], 0), element.animate([{ opacity: 0 }], { duration: 0 })] as Made[];
    expect(asked).toEqual([
      [element, [], 0],
      [element, [{ opacity: 0 }], { duration: 0 }],
    ]);
    expect(made.map((one) => one.effect === null)).toEqual([false, false]);
    leave();
    expect(made.map((one) => [one.cancelled, one.effect, one.onfinish])).toEqual([[true, null, null], [true, null, null]]);
  });
});

// Whoever makes or reads an animation in the interface lets it go. An element with a transition of Svelte's that has none of it
// would keep its whole tree, and nothing on the screen would tell.
describe("the interface's animations", () => {
  const sources = Array.from(new Bun.Glob("src/**/*.svelte").scanSync({ cwd: `${import.meta.dir}/../..`, absolute: true }));
  const markupOf = (source: string) => source.replace(/<script[\s\S]*?<\/script>/g, "").replace(/<!--[\s\S]*?-->/g, "");

  test("every_element_with_a_transition_of_sveltes_lets_go_of_its_animations", async () => {
    const without: string[] = [];
    let found = 0;
    for (const path of sources)
      for (const [line] of markupOf(await Bun.file(path).text()).matchAll(/^.*\s(?:out|in|transition):\w+(?:[=\s>].*)?$/gm)) {
        found += 1;
        if (!line.includes("{@attach letGoOnLeaving}")) without.push(`${path}: ${line.trim()}`);
      }
    expect(without).toEqual([]);
    expect(found).toBeGreaterThan(0);
  });

  test("who_animates_in_script_lets_go_of_it", async () => {
    const without: string[] = [];
    let found = 0;
    for (const path of new Bun.Glob("src/**/*.{svelte,ts}").scanSync({ cwd: `${import.meta.dir}/../..`, absolute: true })) {
      if (path.endsWith(".test.ts") || path.endsWith("/lib/animations.ts")) continue;
      const source = await Bun.file(path).text();
      const made = source.match(/\.animate\(/g)?.length ?? 0;
      found += made;
      // The `letGo` of animations.ts, once for each animation it makes.
      const ended = /import \{[^}]*\bletGo\b[^}]*\} from "[^"]*\/animations"/.test(source) ? (source.match(/\bletGo\(/g)?.length ?? 0) : 0;
      if (ended < made) without.push(path);
    }
    expect(without).toEqual([]);
    expect(found).toBeGreaterThan(0);
  });

  test("nobody_takes_the_transitions_of_the_css_in_script", async () => {
    const taken: string[] = [];
    for (const path of new Bun.Glob("src/**/*.{svelte,ts}").scanSync({ cwd: `${import.meta.dir}/../..`, absolute: true }))
      if (!path.endsWith(".test.ts") && /\.getAnimations\(/.test(await Bun.file(path).text())) taken.push(path);
    expect(taken).toEqual([]);
  });
});

test("a_fade_goes_by_the_opacity_its_element_has_as_it_starts_and_not_by_the_first_one", () => {
  const element = { style: { opacity: "0.8" } } as unknown as Element;
  const { css } = fadeAsSeen(element, { duration: 140 });
  expect([css(1), css(0.5), css(0)]).toEqual(["opacity:0.8", "opacity:0.4", "opacity:0"]);
  (element as HTMLElement).style.opacity = "0";
  expect(css(1)).toBe("opacity:0");
  (element as HTMLElement).style.opacity = "";
  expect(css(1)).toBe("opacity:1");
});
