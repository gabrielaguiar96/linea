// What the third part of owner-mac.ts takes from the person who runs it: the app's test build, and the speech model that a Linea
// on that Mac has already. Both are only read, and looked at before anything opens.
import { constants, copyFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { basename, join } from "node:path";

/** What youtube-real.ts and run-app.ts look for in the binaries' folder. */
const NEEDS = ["linea", "transcribe", "probe", "crispasr", "mra/mediaremote-adapter.pl", "mra/MediaRemoteAdapter.framework", "commit.txt"];

/** The commit of the binaries extracted in `folder`. */
export function commitOf(folder: string): string {
  const missing = NEEDS.filter((name) => !existsSync(join(folder, name)));
  if (missing.length > 0) throw new Error(`the app's binaries lack ${missing.join(", ")}`);
  return readFileSync(join(folder, "commit.txt"), "utf8").trim().split("\n")[0];
}

/** The model the app would download, by the name and the hash the app itself has for it. */
export function pinned(root: string): { file: string; sha256: string } {
  const source = readFileSync(join(root, "crates/linea-sync/src/asr/provision.rs"), "utf8");
  const [file, sha256] = ["MODEL_FILE", "MODEL_SHA256"].map((name) => source.match(new RegExp(`const ${name}: &str = "([^"]+)"`))?.[1]);
  if (!file || !sha256) throw new Error("the app's model was not found in provision.rs");
  return { file, sha256 };
}

/** The model at `from` is that one, byte by byte: the app believes whatever has its name. */
export async function isTheModel(from: string, { file, sha256 }: { file: string; sha256: string }): Promise<void> {
  if (!existsSync(from)) throw new Error(`${from} is not there`);
  const hash = new Bun.CryptoHasher("sha256");
  for await (const chunk of Bun.file(from).stream()) hash.update(chunk);
  if (basename(from) !== file || hash.digest("hex") !== sha256) throw new Error(`${from} is not the model this app uses (${file})`);
}

/** A copy of `from` where the app of the run looks for it. On a Mac's own disk it takes no time and no room. */
export function giveModel(from: string, runtime: string): void {
  mkdirSync(join(runtime, "models"), { recursive: true });
  const to = join(runtime, "models", basename(from));
  if (!existsSync(to)) copyFileSync(from, to, constants.COPYFILE_FICLONE);
}
