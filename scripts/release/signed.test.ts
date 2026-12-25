import { afterEach, beforeEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

describe.skipIf(process.platform === "win32")("signed.sh", () => {
  let dir: string;
  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), "linea-signed-"));
  });
  afterEach(() => rmSync(dir, { recursive: true, force: true }));

  const signed = (env: Record<string, string>, ...command: string[]) => {
    const run = Bun.spawnSync(["bash", join(import.meta.dir, "signed.sh"), "true", dir, ...command], { env: { PATH: process.env.PATH!, ...env } });
    return { code: run.exitCode, said: run.stdout.toString() + run.stderr.toString() };
  };
  const OWNERS = { KEY: "the key", PASSWORD: "its password" };

  test("the_command_has_the_key_and_nothing_is_left_of_it", () => {
    const { code, said } = signed(OWNERS, "sh", "-c", 'cat "$TAURI_SIGNING_PRIVATE_KEY"; echo " $TAURI_SIGNING_PRIVATE_KEY_PASSWORD [${KEY:-}${PASSWORD:-}] $1"', "sh", "and its own words");
    expect({ code, said }).toEqual({ code: 0, said: "the key its password [] and its own words\n" });
    expect(existsSync(join(dir, "key"))).toBe(false);
  });

  test("a_build_that_fails_leaves_no_key_either_and_says_so", () => {
    expect(signed(OWNERS, "sh", "-c", "exit 7").code).toBe(7);
    expect(existsSync(join(dir, "key"))).toBe(false);
  });

  test("a_release_without_its_secrets_builds_nothing", () => {
    for (const env of [{}, { ...OWNERS, KEY: "" }, { ...OWNERS, PASSWORD: "" }]) {
      const { code, said } = signed(env, "echo", "built");
      expect([code, said.includes("built")]).toEqual([1, false]);
    }
  });
});
