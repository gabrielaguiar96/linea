import { describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

// Signed macOS builds die before running any code (AMFI -424) when Info.plist keys
// leak into the signed entitlements. Ported fix: lyric-overlay-plus 48e7fbb4.
const TAURI = join(import.meta.dir, "../src-tauri");
const plistKeys = (path: string) => [...readFileSync(path, "utf8").matchAll(/<key>([^<]+)<\/key>/g)].map((m) => m[1]);

describe("floating window", () => {
  const conf = JSON.parse(readFileSync(join(TAURI, "tauri.conf.json"), "utf8"));

  test("window_is_a_transparent_floating_panel", () => {
    const main = conf.app.windows.find((w: { label: string }) => w.label === "main");
    // No title bar: the window is the player; CSS draws its rounded shape over a transparent window.
    expect(main).toMatchObject({ transparent: true, decorations: false, alwaysOnTop: true, visibleOnAllWorkspaces: true });
    expect([main.width, main.height]).toEqual([600, 600]);
    // 320 wide: the no-lyrics mini-player (autoCompact.COMPACT_SIZE) must fit.
    expect([main.minWidth, main.minHeight]).toEqual([320, 54]);
    // Transparency on the Mac needs the private API flag (and the matching Cargo feature).
    expect(conf.app.macOSPrivateApi).toBe(true);
    expect(readFileSync(join(TAURI, "Cargo.toml"), "utf8")).toContain("macos-private-api");
  });
});

describe("webview security", () => {
  const conf = JSON.parse(readFileSync(join(TAURI, "tauri.conf.json"), "utf8"));

  test("release builds ship a content security policy that only trusts the app", () => {
    const csp: string = conf.app.security.csp;
    expect(typeof csp).toBe("string");
    expect(csp).toContain("default-src 'self'");
    expect(csp).toContain("ipc:");
    expect(csp).not.toContain("unsafe-eval");
    expect(csp).not.toMatch(/script-src[^;]*unsafe-inline/);
  });

  test("dev builds add only the Vite server", () => {
    const dev: string = conf.app.security.devCsp;
    expect(dev).toContain("ws://localhost:5173");
    expect(dev).not.toContain("unsafe-eval");
  });
});

describe("macOS bundle config", () => {
  test("entitlements come from their own file, not Info.plist", () => {
    const conf = JSON.parse(readFileSync(join(TAURI, "tauri.conf.json"), "utf8"));
    expect(conf.bundle.macOS.entitlements).toBe("Entitlements.plist");
  });

  test("Entitlements.plist holds only the JIT entitlements", () => {
    const path = join(TAURI, "Entitlements.plist");
    expect(existsSync(path)).toBe(true);
    expect(plistKeys(path).sort()).toEqual([
      "com.apple.security.cs.allow-jit",
      "com.apple.security.cs.allow-unsigned-executable-memory",
    ]);
  });

  test("Info.plist carries no security entitlements", () => {
    const path = join(TAURI, "Info.plist");
    expect(existsSync(path)).toBe(true);
    expect(plistKeys(path).filter((k) => k.startsWith("com.apple.security."))).toEqual([]);
  });
});
