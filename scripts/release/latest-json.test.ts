import { describe, expect, setDefaultTimeout, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Artifact, complete, latestJson } from "./latest-json";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

const MAC = { path: "out/Linea.app.tar.gz", signature: "mac-sig\n" };
const LINUX = { path: "out/Linea_0.2.0_amd64.AppImage", signature: "linux-sig" };
const WINDOWS = { path: "out/Linea_0.2.0_x64-setup.exe", signature: "win-sig" };
const of = (artifacts: Artifact[], baseUrl?: string) => latestJson({ version: "0.2.0", notes: "what is new", pubDate: "2026-12-24T00:00:00.000Z", artifacts, baseUrl });

describe("latest.json", () => {
  test("latest_json_maps_each_artifact_to_its_platform", () => {
    const base = "https://github.com/gabrielaguiar96/linea/releases/download/v0.2.0";
    const mac = { url: `${base}/Linea.app.tar.gz`, signature: "mac-sig" };
    const linux = { url: `${base}/Linea_0.2.0_amd64.AppImage`, signature: "linux-sig" };
    const windows = { url: `${base}/Linea_0.2.0_x64-setup.exe`, signature: "win-sig" };
    expect(complete(of([MAC, LINUX, WINDOWS]))).toEqual({
      version: "0.2.0",
      notes: "what is new",
      pub_date: "2026-12-24T00:00:00.000Z",
      platforms: { "darwin-aarch64": mac, "darwin-aarch64-app": mac, "linux-x86_64": linux, "linux-x86_64-appimage": linux, "windows-x86_64": windows, "windows-x86_64-nsis": windows },
    });
  });

  test("a_base_url_replaces_the_github_release", () => {
    expect(of([LINUX], "http://127.0.0.1:17920").platforms["linux-x86_64"].url).toBe("http://127.0.0.1:17920/Linea_0.2.0_amd64.AppImage");
  });

  test("a_system_with_no_package_fails", () => {
    expect(() => complete(of([MAC, WINDOWS]))).toThrow("no package for linux-x86_64, linux-x86_64-appimage");
  });

  test("deb_is_never_an_update_target", () => {
    expect(() => of([{ path: "out/linea_0.2.0_amd64.deb", signature: "sig" }])).toThrow("no package the app installs by itself");
  });

  test("two_packages_for_one_system_fail", () => {
    expect(() => of([LINUX, { ...LINUX, path: "old/Linea_0.1.0_amd64.AppImage" }])).toThrow("two packages for linux-x86_64");
  });

  test("a_missing_signature_fails", () => {
    expect(() => of([{ ...MAC, signature: "\n" }])).toThrow("has no signature");
    const dir = mkdtempSync(join(tmpdir(), "linea-latest-"));
    try {
      const [notes, file] = [join(dir, "notes.md"), join(dir, "Linea_0.2.0_amd64.AppImage")];
      writeFileSync(notes, "notes");
      writeFileSync(file, "package");
      const run = () => Bun.spawnSync(["bun", join(import.meta.dir, "latest-json.ts"), "--version", "0.2.0", "--notes", notes, "--partial", file]);
      expect(run().exitCode).not.toBe(0);
      writeFileSync(`${file}.sig`, "sig\n");
      expect(JSON.parse(run().stdout.toString()).platforms["linux-x86_64"].signature).toBe("sig");
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
