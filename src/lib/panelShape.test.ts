// The window is transparent: the rounded edge of the surface it shows is the window's shape. In macOS's
// WKWebView, a surface painted into the page's own layer kept square corners after the window shrank
// within one surface (the CI captures `column-dark` and `nolyrics`, run 49948997486): WebKit redrew the
// surface inside its rounded edge and left the old frame's opaque pixels outside its new corners. Every
// window surface's root is its own compositing layer, rounded by a `clip-path` applied when the layers
// are composited: one rule, `.window-shape` in tokens.css. These tests fail if the rule loses either, if a
// root goes without it or overrides it, or if a component rounds a window by hand, none of which a Linux
// or Chromium capture would show.
import { describe, expect, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";

const SRC = join(import.meta.dir, "..");

/** The declarations of `selector`'s rule in `css`, property to value. */
function declarationsOf(css: string, selector: string): Map<string, string> {
  const start = css.indexOf(`${selector} {`);
  expect({ selector, found: start >= 0 }).toEqual({ selector, found: true });
  const body = css.slice(start + selector.length + 2, css.indexOf("}", start)).replace(/\/\*[\s\S]*?\*\//g, "");
  const declarations = new Map<string, string>();
  for (const declaration of body.split(";")) {
    const colon = declaration.indexOf(":");
    if (colon > 0) declarations.set(declaration.slice(0, colon).trim(), declaration.slice(colon + 1).trim());
  }
  return declarations;
}

const styleOf = (source: string) => {
  const at = source.indexOf("<style>");
  return at < 0 ? "" : source.slice(at, source.indexOf("</style>", at));
};

/** The `class` attribute of the component's first element: its root. */
function rootClasses(source: string): string[] {
  const markup = source
    .replace(/<script[\s\S]*?<\/script>/g, "")
    .replace(/<style>[\s\S]*?<\/style>/g, "")
    .replace(/<!--[\s\S]*?-->/g, "");
  const root = markup.match(/<[a-z][\w-]*\b[^>]*>/);
  expect(root).not.toBeNull();
  return (root![0].match(/\bclass="([^"]*)"/)?.[1] ?? "").split(/\s+/);
}

/** Every window surface: the component, its root's own class. */
const WINDOW_ROOTS = [
  { file: "lib/FloatingPanel.svelte", root: ".floating-panel" },
  { file: "lib/Playing.svelte", root: ".playing" },
];

const SHAPE = ["border-radius", "overflow", "transform", "clip-path"];

describe("the window's rounded edge", () => {
  const shapeRule = () => declarationsOf(readFileSync(join(SRC, "tokens.css"), "utf8"), ".window-shape");

  test("is its own compositing layer, never the page's", () => {
    expect(shapeRule().get("transform")).toBe("translateZ(0)");
  });

  test("is applied when the layers are composited, at the panel's radius", () => {
    const shape = shapeRule();
    expect(shape.get("clip-path")).toBe("inset(0 round var(--panel-radius))");
    expect(shape.get("border-radius")).toBe("var(--panel-radius)");
    expect(shape.get("overflow")).toBe("hidden");
  });

  for (const { file, root } of WINDOW_ROOTS) {
    test(`${file}'s root takes it and overrides none of it`, () => {
      const source = readFileSync(join(SRC, file), "utf8");
      const classes = rootClasses(source);
      expect(classes).toContain(root.slice(1));
      expect(classes).toContain("window-shape");
      const own = declarationsOf(styleOf(source), root);
      expect(SHAPE.filter((property) => own.has(property))).toEqual([]);
    });
  }

  test("no component rounds a window by hand", () => {
    const svelte: string[] = [];
    const walk = (dir: string) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const path = join(dir, entry.name);
        if (entry.isDirectory()) walk(path);
        else if (entry.name.endsWith(".svelte")) svelte.push(path);
      }
    };
    walk(SRC);
    expect(svelte.length).toBeGreaterThan(WINDOW_ROOTS.length);
    const byHand = svelte
      .filter((path) => /var\(--(panel-radius|radius-panel)\)/.test(styleOf(readFileSync(path, "utf8"))))
      .map((path) => relative(SRC, path));
    expect(byHand).toEqual([]);
  });
});

describe("the YouTube video's rounded corners", () => {
  const markup = readFileSync(join(SRC, "player/PlayerFrame.svelte"), "utf8");
  const frame = () => styleOf(markup);
  const inside = markup.indexOf('<div class="frame__clip"');

  test("are a clip on the video's ancestor, applied when the layers are composited", () => {
    // As `.window-shape` rounds the window: `overflow` with a radius alone does not reliably round a layer in WebKit.
    expect(markup.slice(inside, markup.indexOf(">", inside))).toContain('style:clip-path="inset(0 round {radius}px)"');
    expect(declarationsOf(frame(), ".frame__clip").get("overflow")).toBe("hidden");
  });

  test("cast the shadow from the box outside the clip, which would cut it", () => {
    const box = declarationsOf(frame(), ".frame");
    // The place's own (`places.ts`): on the box, in its style, and nowhere inside it.
    expect(markup.match(/style:box-shadow=\{shadow\}/g)).toHaveLength(1);
    expect(markup.indexOf("style:box-shadow")).toBeLessThan(inside);
    expect(box.has("clip-path")).toBe(false);
    expect(markup.slice(0, inside)).toContain('style:border-radius="{radius}px"');
  });
});
