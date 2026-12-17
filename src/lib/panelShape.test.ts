// The window is transparent: the floating panel's rounded edge is the window's shape. In macOS's
// WKWebView, a panel painted into the page's own layer kept square corners after the window shrank
// within one surface (the CI captures `column-dark` and `nolyrics`, run 49948997486): WebKit redrew the
// panel inside its rounded edge and left the old frame's opaque pixels outside its new corners. The panel
// is its own compositing layer, rounded by a `clip-path` applied when the layers are composited. These
// tests fail if either goes, which no Linux or Chromium capture would show.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

/** The declarations of `selector`'s rule in the component's `<style>`, property to value. */
function rule(file: string, selector: string): Map<string, string> {
  const source = readFileSync(join(import.meta.dir, file), "utf8");
  const style = source.slice(source.indexOf("<style>"));
  const start = style.indexOf(`${selector} {`);
  expect(start).toBeGreaterThanOrEqual(0);
  const body = style.slice(start + selector.length + 2, style.indexOf("}", start)).replace(/\/\*[\s\S]*?\*\//g, "");
  const declarations = new Map<string, string>();
  for (const declaration of body.split(";")) {
    const colon = declaration.indexOf(":");
    if (colon > 0) declarations.set(declaration.slice(0, colon).trim(), declaration.slice(colon + 1).trim());
  }
  return declarations;
}

describe("the floating panel's rounded edge", () => {
  const panel = rule("FloatingPanel.svelte", ".floating-panel");

  test("is the panel's own compositing layer, never the page's", () => {
    expect(panel.get("transform")).toBe("translateZ(0)");
  });

  test("is applied when the layers are composited, at the panel's radius", () => {
    expect(panel.get("clip-path")).toBe("inset(0 round var(--panel-radius))");
    expect(panel.get("border-radius")).toBe("var(--panel-radius)");
    expect(panel.get("overflow")).toBe("hidden");
  });
});
