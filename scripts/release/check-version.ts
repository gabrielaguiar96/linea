#!/usr/bin/env bun
// `bun scripts/release/check-version.ts TAG`: 0 only when TAG is `v` and the version of the Cargo.toml, with its notes
// written. GitHub takes a tag with a suffix for a pre-release, which `releases/latest`, where the app looks, leaves out.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

const ROOT = join(import.meta.dir, "../..");

export const cargoVersion = () => /^version = "(.+)"$/m.exec(readFileSync(join(ROOT, "src-tauri/Cargo.toml"), "utf8"))?.[1] ?? "";

/** What is wrong with releasing `version` as `tag`; `null` when nothing is. */
export function wrongTag(tag: string, version: string): string | null {
  if (!/^\d+\.\d+\.\d+$/.test(version)) return `${version || "nothing"} is no version to release`;
  return tag === `v${version}` ? null : `the tag is ${tag || "empty"}, and the version v${version}`;
}

if (import.meta.main) {
  const version = cargoVersion();
  const notes = `docs/releases/v${version}.md`;
  const wrong = wrongTag(process.argv[2] ?? "", version) ?? (existsSync(join(ROOT, notes)) ? null : `${notes} is not there`);
  if (wrong) {
    console.error(`check-version: ${wrong}`);
    process.exit(1);
  }
  console.log(version);
}
