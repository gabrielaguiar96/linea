import { expect, setDefaultTimeout, test } from "bun:test";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

const PACKAGES = ["mac/Linea_0.2.0_aarch64.dmg", "mac/Linea.app.tar.gz", "mac/Linea.app.tar.gz.sig", "linux/deb/Linea_0.2.0_amd64.deb", "linux/deb/Linea_0.2.0_amd64.deb.sig", "linux/appimage/Linea_0.2.0_amd64.AppImage", "linux/appimage/Linea_0.2.0_amd64.AppImage.sig", "linux/appimage/Linea_0.2.0_amd64.AppImage.packages.txt", "windows/Linea_0.2.0_x64-setup.exe", "windows/Linea_0.2.0_x64-setup.exe.sig"];

test.skipIf(process.platform === "win32")("a_release_has_every_package_and_says_where_each_is", () => {
  const dir = mkdtempSync(join(tmpdir(), "linea-assemble-"));
  try {
    const assemble = (out: string) => Bun.spawnSync(["sh", join(import.meta.dir, "assemble.sh"), join(dir, "in"), join(dir, out), "0.2.0", join(dir, "notes.md")]);
    writeFileSync(join(dir, "notes.md"), "what is new\n");
    for (const file of PACKAGES) {
      expect(assemble("early").exitCode).not.toBe(0);
      mkdirSync(join(dir, "in", file, ".."), { recursive: true });
      writeFileSync(join(dir, "in", file), `of ${basename(file)}`);
    }
    expect(assemble("out").exitCode).toBe(0);
    const files = readdirSync(join(dir, "out"));
    expect([...files].sort()).toEqual(["latest.json", ...PACKAGES.map((file) => basename(file)).filter((file) => !file.endsWith(".deb.sig"))].sort());
    // Each address is a file of the release, and each signature is that file's.
    const { platforms } = JSON.parse(readFileSync(join(dir, "out/latest.json"), "utf8")) as { platforms: Record<string, { url: string; signature: string }> };
    for (const { url, signature } of Object.values(platforms)) {
      expect(url).toStartWith("https://github.com/gabrielaguiar96/linea/releases/download/v0.2.0/");
      expect(files).toContain(basename(url));
      expect(signature).toBe(`of ${basename(url)}.sig`);
    }
    writeFileSync(join(dir, "in/linux/Linea_0.1.0_amd64.AppImage"), "an old one");
    expect(assemble("twice").exitCode).not.toBe(0);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
