import { describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

// Signed macOS builds die before running any code (AMFI -424) when Info.plist keys
// leak into the signed entitlements. Ported fix: lyric-overlay-plus 48e7fbb4.
const TAURI = join(import.meta.dir, "../src-tauri");
const plistKeys = (path: string) => [...readFileSync(path, "utf8").matchAll(/<key>([^<]+)<\/key>/g)].map((m) => m[1]);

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
