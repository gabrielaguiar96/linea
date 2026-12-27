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
    // 320 wide: the no-lyrics mini-player (autoCompact.COMPACT_SIZES) must fit.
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

  // YouTube Music's page is a webview of its own: this one frames, loads and reaches nothing remote.
  test("the_global_csp_reaches_nothing_but_the_app", () => {
    const before = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src ipc: http://ipc.localhost";
    expect(conf.app.security.csp).toBe(before);
    expect(conf.app.security.devCsp).toBe(before + " ws://localhost:5173 http://localhost:5173");
  });
});

describe("player mode", () => {
  const conf = JSON.parse(readFileSync(join(TAURI, "tauri.conf.json"), "utf8"));

  // The app creates `main` itself (for its `on_new_window`), from this same entry.
  test("the_main_window_is_created_by_the_app", () => {
    expect(conf.app.windows).toHaveLength(1);
    expect(conf.app.windows[0]).toEqual({
      label: "main",
      create: false,
      title: "Linea",
      width: 600,
      height: 600,
      minWidth: 320,
      minHeight: 54,
      transparent: true,
      decorations: false,
      alwaysOnTop: true,
      visibleOnAllWorkspaces: true,
      resizable: true,
      visible: false,
      shadow: false,
    });
  });
});

describe("macOS bundle config", () => {
  test("entitlements come from their own file, not Info.plist", () => {
    const conf = JSON.parse(readFileSync(join(TAURI, "tauri.conf.json"), "utf8"));
    expect(conf.bundle.macOS.entitlements).toBe("Entitlements.plist");
  });

  test("Entitlements.plist holds the JIT's entitlements and the one that lets macOS ask about Spotify's volume, no more", () => {
    const path = join(TAURI, "Entitlements.plist");
    expect(existsSync(path)).toBe(true);
    expect(plistKeys(path).sort()).toEqual([
      "com.apple.security.automation.apple-events",
      "com.apple.security.cs.allow-jit",
      "com.apple.security.cs.allow-unsigned-executable-memory",
    ]);
  });

  // Without its text macOS asks nothing and answers no for the person.
  test("what macOS says as it asks is in the app's two languages", () => {
    const files = JSON.parse(readFileSync(join(TAURI, "tauri.bundle-macos.conf.json.in"), "utf8")).bundle.macOS.files as Record<string, string>;
    const said = (language: string) => {
      const file = files[`Resources/${language}.lproj/InfoPlist.strings`]!;
      return /^"NSAppleEventsUsageDescription" = "(.+)";$/m.exec(readFileSync(join(TAURI, file), "utf8"))?.[1];
    };
    expect(said("en")).toContain("Spotify and Apple Music");
    expect(said("pt-BR")).toContain("Spotify e do Apple Music");
    // In any other language, the app's own: English.
    expect(readFileSync(join(TAURI, "Info.plist"), "utf8")).toContain(`<key>NSAppleEventsUsageDescription</key>\n  <string>${said("en")}</string>`);
  });

  test("Info.plist carries no security entitlements", () => {
    const path = join(TAURI, "Info.plist");
    expect(existsSync(path)).toBe(true);
    expect(plistKeys(path).filter((k) => k.startsWith("com.apple.security."))).toEqual([]);
  });
});

test("on_windows_the_page_reaches_the_app_by_one_channel", () => {
  // WebView2 may let a request to `http://ipc.localhost` under way as a window is asked for go on to whatever listens
  // on port 80: the command ran, its answer is lost, and Tauri asks for it again by its other channel. With
  // the first one closed by the policy, every command goes by the other from the start, once.
  const config = (name: string) => JSON.parse(readFileSync(join(import.meta.dir, "../src-tauri", name), "utf8")).app.security as Record<"csp" | "devCsp", string>;
  const [every, windows] = [config("tauri.conf.json"), config("tauri.windows.conf.json")];
  expect(every.csp).toContain("connect-src ipc: http://ipc.localhost");
  // The rest is the same policy.
  expect(windows.csp).toBe(every.csp.replace("connect-src ipc: http://ipc.localhost", "connect-src 'none'"));
  expect(windows.devCsp).toBe(every.devCsp.replace("ipc: http://ipc.localhost ", ""));
});
