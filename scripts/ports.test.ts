import { expect, setDefaultTimeout, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

// It reads the whole repository, on a disk that others may be using.
setDefaultTimeout(60_000);

// A fixed port of ours never sits where a system takes the source ports of its outgoing connections: Linux from
// 32768, macOS and Windows from 49152. Any connection of the machine may hold it there, alive or in TIME_WAIT, and
// the app or a fake then cannot listen on it (the CI's `app-linux`, 2026-12-23: "cannot listen on 47900").
const EPHEMERAL_FROM = 32_768;
/** The ranges' own starts, as the comments say them. */
const SAID = [32_768, 49_152];
const root = join(import.meta.dir, "..");

/** What gives a number away as a port: the local host before it, or a name that says so on its line. */
const LOCAL = /(?:127\.0\.0\.1|localhost)[":,\s]*(\d{4,5})\b/g;
const NAMED = /port|fake\(/i;

/** The fixed ports a file names. */
function portsOf(text: string): number[] {
  return text.split("\n").flatMap((line) => {
    const found = NAMED.test(line) ? line.matchAll(/(?<![\w.#])(\d{5})\b(?!\.\d)/g) : line.matchAll(LOCAL);
    return [...found].map((match) => Number(match[1])).filter((port) => port > 1024 && port < 65_536);
  });
}

test("the_reading_finds_a_port_however_it_is_written", () => {
  expect(portsOf("LINEA_LRCLIB_URL: http://127.0.0.1:47912")).toEqual([47912]);
  expect(portsOf("export LINEA_CONTROL_PORT=\"${LINEA_CONTROL_PORT:-47900}\"")).toEqual([47900]);
  expect(portsOf("pub const DEFAULT_PORT: u16 = 47900;")).toEqual([47900]);
  expect(portsOf("startLrclibFake(47915, CAPTURE_TRACKS);")).toEqual([47915]);
  expect(portsOf("the first line at 45678 ms")).toEqual([]);
});

test("no_fixed_port_is_one_the_system_gives_to_outgoing_connections", () => {
  // Every file that runs or says how to run: the plans and spikes of the past are records.
  const folders = [".github", "scripts", "tools", "tests", "src-tauri", "crates", "src", "extension"];
  const files = ["AGENTS.md", ...folders.flatMap((folder) => readdirSync(join(root, folder), { recursive: true, encoding: "utf8" }).map((file) => `${folder}/${file.replaceAll("\\", "/")}`))];
  const read = files.filter((file) => /\.(ts|js|svelte|rs|sh|yml|md|toml|json)$/.test(file) && !file.endsWith("ports.test.ts") && !/\/fixtures\/|gen\/schemas|\/(?:target|node_modules)\//.test(file));
  expect(read).toContain("src-tauri/src/control/server.rs");
  const out = read.flatMap((file) => portsOf(readFileSync(join(root, file), "utf8")).filter((port) => port >= EPHEMERAL_FROM && !SAID.includes(port)).map((port) => `${file}: ${port}`));
  expect(out).toEqual([]);
});
