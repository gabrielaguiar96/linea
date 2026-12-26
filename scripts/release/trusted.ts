#!/usr/bin/env bun
// `bun scripts/release/trusted.ts FOLDER VERSION`: 0 only when an app with the key of this tree's tauri.conf.json would install
// every package of FOLDER that has a `.sig`, as VERSION. The bundler only warns of a private key that is not the other half
// of that one, and the people of a release signed so could never be given another version. What is checked is what
// tauri-plugin-updater checks (`verify_signature`): minisign's two signatures, and the version inside the second.
import { createHash, createPublicKey, verify } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const ED25519 = Buffer.from("302a300506032b6570032100", "hex"); // what comes before a raw key in its DER form
const text = (base64: string) => Buffer.from(base64.trim(), "base64").toString("utf8").split(/\r?\n/);

/** Why an app that trusts `pubkey` would refuse `content` signed by `signature` (both as Tauri writes them) as `version`;
 *  `null` when it would not. */
export function refused(content: Uint8Array, signature: string, pubkey: string, version: string): string | null {
  const key = Buffer.from(text(pubkey)[1] ?? "", "base64"); // "Ed", the key's id, the key
  const [, line = "", comment = "", whole = ""] = text(signature);
  const signed = Buffer.from(line, "base64"); // "ED" (of the content's hash), the key's id, the signature
  if (key.length !== 42) return "the key in tauri.conf.json is no minisign key";
  if (signed.length !== 74 || signed.toString("latin1", 0, 2) !== "ED") return "its signature is no minisign one";
  if (!signed.subarray(2, 10).equals(key.subarray(2, 10))) return "it is signed by another key than the one in tauri.conf.json";
  const by = createPublicKey({ key: Buffer.concat([ED25519, key.subarray(10)]), format: "der", type: "spki" });
  const ours = (data: Buffer, by64: Buffer) => by64.length === 64 && verify(null, data, by, by64);
  if (!ours(createHash("blake2b512").update(content).digest(), signed.subarray(10))) return "its signature is of another file";
  const said = comment.replace(/^trusted comment: /, "");
  if (!ours(Buffer.concat([signed.subarray(10), Buffer.from(said)]), Buffer.from(whole, "base64"))) return "what its signature says of it was changed";
  const of = said.split("\t").find((part) => part.startsWith("version:"))?.slice("version:".length);
  return of === version ? null : `it is signed as ${of ?? "no version"}, not ${version}`;
}

if (import.meta.main) {
  const [folder, version] = process.argv.slice(2);
  if (!folder || !version) throw new Error("usage: bun scripts/release/trusted.ts FOLDER VERSION");
  const { pubkey } = JSON.parse(readFileSync(join(import.meta.dir, "../../src-tauri/tauri.conf.json"), "utf8")).plugins.updater;
  const names = readdirSync(folder).filter((name) => name.endsWith(".sig")).map((name) => name.slice(0, -".sig".length));
  // The three the app installs by itself (latest-json.ts).
  if (names.length !== 3) throw new Error(`${names.length} signed packages, not 3: ${names.join(", ")}`);
  let wrong = false;
  for (const name of names) {
    const why = refused(readFileSync(join(folder, name)), readFileSync(join(folder, `${name}.sig`), "utf8"), pubkey, version);
    console.error(`trusted: ${name}: ${why ?? "ok"}`);
    wrong ||= why !== null;
  }
  process.exit(wrong ? 1 : 0);
}
