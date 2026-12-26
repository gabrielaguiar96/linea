import { expect, setDefaultTimeout, test } from "bun:test";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { files, zip } from "./pack";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

const root = join(import.meta.dir, "../..");
const json = (path: string) => JSON.parse(readFileSync(join(root, path), "utf8"));

test("the_store_package_has_no_key_and_the_apps_version", () => {
  const { key, ...own } = json("extension/manifest.json");
  expect(key).toBeString();
  expect(JSON.parse(files().get("manifest.json")!.toString())).toEqual({ ...own, version: json("package.json").version });
});

test("the_package_has_what_the_extension_uses_and_nothing_else", () => {
  expect([...files().keys()].filter((file) => !/^icons\/icon-\d+\.png$/.test(file))).toEqual([
    "manifest.json", "_locales/en/messages.json", "_locales/pt_BR/messages.json", "background.js", "captions-hide.js", "consent.js", "content-scripts.js",
    "fonts/OFL.txt", "fonts/inter-variable-latin.woff2", "lifecycle.js", "options.html", "options.js", "page-state.js", "player.js", "provider.js", "report.js", "video-geometry.js",
  ]);
});

test("another_program_reads_the_zip", async () => {
  const [folder, all] = [mkdtempSync(join(tmpdir(), "linea-pack-")), files()];
  writeFileSync(join(folder, "a.zip"), zip(all));
  // `tar` reads ZIPs on macOS and Windows (bsdtar); Linux's does not, and has Python.
  const read = ["-c", "import sys, zipfile; z = zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; z.extractall(sys.argv[2])", join(folder, "a.zip"), folder];
  const run = process.platform === "linux" ? Bun.spawnSync(["python3", ...read]) : Bun.spawnSync(["tar", "-xf", join(folder, "a.zip"), "-C", folder]);
  expect(run.stderr.toString()).toBe("");
  for (const [file, bytes] of all) expect(readFileSync(join(folder, file)).equals(bytes)).toBe(true);
});
