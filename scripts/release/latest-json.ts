#!/usr/bin/env bun
// What the app of every person reads to know the last version (`latest.json` of the release, tauri-plugin-updater's format):
//
//   bun scripts/release/latest-json.ts --version V --notes FILE [--base-url URL] PACKAGE... > latest.json
//
// Each PACKAGE is one the app installs by itself, beside its `.sig`. A `.deb` never is: the app installed by one only
// says that there is a new version, which it learns by the plain key of its system.
import { existsSync, readFileSync } from "node:fs";
import { basename } from "node:path";
import { parseArgs } from "node:util";

export interface Artifact {
  path: string;
  signature: string;
}

const KEYS: [suffix: string, keys: string[]][] = [
  [".app.tar.gz", ["darwin-aarch64", "darwin-aarch64-app"]],
  [".AppImage", ["linux-x86_64", "linux-x86_64-appimage"]],
  ["-setup.exe", ["windows-x86_64", "windows-x86_64-nsis"]],
];

export function latestJson({ version, notes, pubDate, artifacts, baseUrl }: { version: string; notes: string; pubDate: string; artifacts: Artifact[]; baseUrl?: string }) {
  const base = baseUrl ?? `https://github.com/gabrielaguiar96/linea/releases/download/v${version}`;
  const platforms: Record<string, { url: string; signature: string }> = {};
  for (const { path, signature } of artifacts) {
    const keys = KEYS.find(([suffix]) => path.endsWith(suffix))?.[1];
    if (!keys) throw new Error(`${basename(path)} is no package the app installs by itself`);
    if (keys[0] in platforms) throw new Error(`two packages for ${keys[0]}`);
    if (!signature.trim()) throw new Error(`${basename(path)} has no signature`);
    // GitHub turns a space of an asset's name into a dot; none of ours may have one.
    if (/\s/.test(basename(path))) throw new Error(`a space in ${basename(path)}`);
    for (const key of keys) platforms[key] = { url: `${base}/${basename(path)}`, signature: signature.trim() };
  }
  return { version, notes, pub_date: pubDate, platforms };
}

/** Every system has its package: a release that leaves one out would tell its people nothing, for good. */
export function complete(latest: ReturnType<typeof latestJson>) {
  const missing = KEYS.flatMap(([, keys]) => keys).filter((key) => !(key in latest.platforms));
  if (missing.length > 0) throw new Error(`no package for ${missing.join(", ")}`);
  return latest;
}

if (import.meta.main) {
  const { values, positionals } = parseArgs({ options: { version: { type: "string" }, notes: { type: "string" }, "base-url": { type: "string" }, partial: { type: "boolean" } }, allowPositionals: true });
  if (!values.version || !values.notes) throw new Error("--version and --notes are required");
  const artifacts = positionals.map((path) => {
    if (!existsSync(`${path}.sig`)) throw new Error(`${path}.sig is not there`);
    return { path, signature: readFileSync(`${path}.sig`, "utf8") };
  });
  const latest = latestJson({ version: values.version, notes: readFileSync(values.notes, "utf8").trim(), pubDate: new Date().toISOString(), artifacts, baseUrl: values["base-url"] });
  // `--partial`: the update e2e serves one system's package alone.
  console.log(JSON.stringify(values.partial ? latest : complete(latest), null, 2));
}
