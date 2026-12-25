#!/usr/bin/env bun
// `bun scripts/release/check-version.ts TAG`: 0 only when TAG is `v` and the version of the Cargo.toml, with its notes
// written, and the app of that version can take the next one. GitHub takes a tag with a suffix for a pre-release, which `releases/latest`, where the app looks, leaves out.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

const ROOT = join(import.meta.dir, "../..");

export const cargoVersion = () => /^version = "(.+)"$/m.exec(readFileSync(join(ROOT, "src-tauri/Cargo.toml"), "utf8"))?.[1] ?? "";

/** What is wrong with releasing `version` as `tag`; `null` when nothing is. */
export function wrongTag(tag: string, version: string): string | null {
  if (!/^\d+\.\d+\.\d+$/.test(version)) return `${version || "nothing"} is no version to release`;
  return tag === `v${version}` ? null : `the tag is ${tag || "empty"}, and the version v${version}`;
}

type Config = { bundle?: { createUpdaterArtifacts?: unknown }; plugins?: { updater?: { pubkey?: unknown; requireSignedVersion?: unknown; endpoints?: unknown } } };

/** What is wrong with how the released app would trust a new version (`tauri.conf.json`); `null` when nothing is. An app that
 *  went out without one of these cannot be told of it later. */
export function wrongUpdater({ bundle, plugins }: Config): string | null {
  const { pubkey, requireSignedVersion, endpoints } = plugins?.updater ?? {};
  if (typeof pubkey !== "string" || !pubkey.trim()) return "no owner's key in tauri.conf.json (plugins.updater.pubkey)";
  // Without it an old package, truly signed, could be offered as a new one.
  if (requireSignedVersion !== true) return "plugins.updater.requireSignedVersion is not true";
  if (!Array.isArray(endpoints) || endpoints.length === 0 || !endpoints.every((url) => String(url).startsWith("https://"))) return "plugins.updater.endpoints are not all https";
  return bundle?.createUpdaterArtifacts === true ? null : "bundle.createUpdaterArtifacts is not true";
}

if (import.meta.main) {
  const version = cargoVersion();
  const notes = `docs/releases/v${version}.md`;
  const wrong = wrongTag(process.argv[2] ?? "", version) ?? (existsSync(join(ROOT, notes)) ? null : `${notes} is not there`) ?? wrongUpdater(JSON.parse(readFileSync(join(ROOT, "src-tauri/tauri.conf.json"), "utf8")));
  if (wrong) {
    console.error(`check-version: ${wrong}`);
    process.exit(1);
  }
  console.log(version);
}
