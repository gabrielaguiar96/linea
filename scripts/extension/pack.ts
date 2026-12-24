// The browser's extension as the stores take it: `bun scripts/extension/pack.ts [out.zip]` (default
// `target/linea-extension.zip`). Only what the manifest uses, with the app's version, and with no `key`: the Chrome Web
// Store refuses one that is not the item's own.
import { mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { crc32, deflateRawSync } from "node:zlib";

const ROOT = join(import.meta.dir, "../..");
const EXTENSION = join(ROOT, "extension");

interface Manifest {
  key?: string;
  version: string;
  background: { service_worker: string };
  options_ui: { page: string };
  icons: Record<string, string>;
  content_scripts: { js: string[] }[];
}

/** Every file of the package, by its path in it. */
export function files(): Map<string, Buffer> {
  const { key: _, ...manifest } = JSON.parse(readFileSync(join(EXTENSION, "manifest.json"), "utf8")) as Manifest;
  manifest.version = (JSON.parse(readFileSync(join(ROOT, "package.json"), "utf8")) as { version: string }).version;
  const page = manifest.options_ui.page;
  const named = [
    manifest.background.service_worker,
    page,
    ...[...readFileSync(join(EXTENSION, page), "utf8").matchAll(/<script src="([^"]+)"/g)].map((match) => match[1]),
    ...Object.values(manifest.icons),
    ...manifest.content_scripts.flatMap(({ js }) => js),
    ...[...new Bun.Glob("_locales/*/messages.json").scanSync(EXTENSION)].map((file) => file.replaceAll("\\", "/")),
  ];
  const read = [...new Set(named)].sort().map((file): [string, Buffer] => [file, readFileSync(join(EXTENSION, file))]);
  return new Map([["manifest.json", Buffer.from(`${JSON.stringify(manifest, null, 2)}\n`)], ...read]);
}

/** A ZIP of `entries`, the same bytes for the same files: every date is the format's first. */
export function zip(entries: Map<string, Buffer>): Buffer {
  const [parts, directory]: Buffer[][] = [[], []];
  let offset = 0;
  for (const [name, bytes] of entries) {
    const [path, packed] = [Buffer.from(name), deflateRawSync(bytes, { level: 9 })];
    const common = Buffer.alloc(26);
    [20, 0x0800, 8, 0, 0x21].forEach((value, i) => common.writeUInt16LE(value, i * 2));
    common.writeUInt32LE(crc32(bytes), 10);
    common.writeUInt32LE(packed.length, 14);
    common.writeUInt32LE(bytes.length, 18);
    common.writeUInt16LE(path.length, 22);
    const local = Buffer.concat([Buffer.from("PK\x03\x04"), common, path, packed]);
    const tail = Buffer.alloc(14);
    tail.writeUInt32LE(offset, 10);
    directory.push(Buffer.concat([Buffer.from("PK\x01\x02\x14\x00"), common, tail, path]));
    parts.push(local);
    offset += local.length;
  }
  const end = Buffer.alloc(18);
  end.writeUInt16LE(entries.size, 4);
  end.writeUInt16LE(entries.size, 6);
  end.writeUInt32LE(Buffer.concat(directory).length, 8);
  end.writeUInt32LE(offset, 12);
  return Buffer.concat([...parts, ...directory, Buffer.from("PK\x05\x06"), end]);
}

if (import.meta.main) {
  const out = process.argv[2] ?? join(ROOT, "target/linea-extension.zip");
  mkdirSync(dirname(out), { recursive: true });
  const packed = files();
  await Bun.write(out, zip(packed));
  console.log([out, ...packed.keys()].join("\n"));
}
