import { afterAll, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { commitOf, giveModel, isTheModel, pinned } from "./owner-mac-app";

const dir = mkdtempSync(join(tmpdir(), "owner-mac-app-"));
afterAll(() => rmSync(dir, { recursive: true, force: true }));

test("the_app_is_whole_or_nothing_opens", () => {
  const app = join(dir, "app");
  mkdirSync(join(app, "mra", "MediaRemoteAdapter.framework"), { recursive: true });
  for (const name of ["linea", "transcribe", "probe", "mra/mediaremote-adapter.pl"]) writeFileSync(join(app, name), "");
  writeFileSync(join(app, "commit.txt"), "the-branchs\nthe-merge\n");
  expect(() => commitOf(app)).toThrow("lack crispasr");
  writeFileSync(join(app, "crispasr"), "");
  expect(commitOf(app)).toBe("the-branchs");
});

test("only_the_apps_own_model_is_taken_and_it_is_only_read", async () => {
  const real = pinned(join(import.meta.dir, "../.."));
  expect([real.file, real.sha256]).toEqual([expect.stringMatching(/\.gguf$/), expect.stringMatching(/^[0-9a-f]{64}$/)]);
  const from = join(dir, "a.gguf");
  writeFileSync(from, "a model");
  const model = { file: "a.gguf", sha256: new Bun.CryptoHasher("sha256").update("a model").digest("hex") };
  await isTheModel(from, model);
  expect(isTheModel(from, { ...model, sha256: real.sha256 })).rejects.toThrow("is not the model");
  expect(isTheModel(from, { ...model, file: "b.gguf" })).rejects.toThrow("is not the model");
  expect(isTheModel(join(dir, "none.gguf"), model)).rejects.toThrow("is not there");
  const before = statSync(from);
  const runtime = join(dir, "runtime");
  giveModel(from, runtime);
  // Changed or gone with the run, the person's stays.
  writeFileSync(join(runtime, "models", "a.gguf"), "spoilt");
  rmSync(runtime, { recursive: true });
  expect([readFileSync(from, "utf8"), statSync(from).ino, statSync(from).mtimeMs]).toEqual(["a model", before.ino, before.mtimeMs]);
});
