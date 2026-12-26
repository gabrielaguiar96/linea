import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { refused } from "./trusted";

const ROOT = join(import.meta.dir, "../..");

describe("trusted", () => {
  const dir = mkdtempSync(join(tmpdir(), "linea-trusted-"));
  const file = join(dir, "Linea.AppImage");
  const signer = (...args: string[]) => {
    const run = Bun.spawnSync(["bun", "x", "tauri", "signer", ...args], { cwd: ROOT, env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "test" } });
    if (run.exitCode !== 0) throw new Error(run.stderr.toString());
  };
  const read = (name: string) => readFileSync(join(dir, name), "utf8");
  let [content, signature] = [new Uint8Array(), ""];

  // By the bundler's own signer, as a release is.
  beforeAll(() => {
    for (const key of ["owner", "other"]) signer("generate", "--ci", "-p", "test", "-w", join(dir, key));
    writeFileSync(file, "a package");
    signer("sign", "-f", join(dir, "owner"), "--app-version", "0.1.0", file);
    [content, signature] = [readFileSync(file), read("Linea.AppImage.sig")];
  }, 30_000);
  afterAll(() => rmSync(dir, { recursive: true, force: true }));

  test("a_package_of_the_owner_is_taken_as_its_own_version_alone", () => {
    expect(refused(content, signature, read("owner.pub"), "0.1.0")).toBeNull();
    expect(refused(content, signature, read("owner.pub"), "0.1.1")).toBe("it is signed as 0.1.0, not 0.1.1");
  });

  test("a_key_that_is_not_the_other_half_is_said", () => {
    expect(refused(content, signature, read("other.pub"), "0.1.0")).toContain("another key");
    // The same id with another key behind it.
    const [ours, theirs] = ["owner.pub", "other.pub"].map((name) => Buffer.from(Buffer.from(read(name), "base64").toString().split("\n")[1], "base64"));
    const forged = Buffer.from(`untrusted comment: x\n${Buffer.concat([ours.subarray(0, 10), theirs.subarray(10)]).toString("base64")}\n`).toString("base64");
    expect(refused(content, signature, forged, "0.1.0")).toBe("its signature is of another file");
  });

  test("a_changed_package_or_version_is_said", () => {
    expect(refused(Buffer.from("another"), signature, read("owner.pub"), "0.1.0")).toBe("its signature is of another file");
    const later = Buffer.from(Buffer.from(signature, "base64").toString().replace("version:0.1.0", "version:0.1.1")).toString("base64");
    expect(refused(content, later, read("owner.pub"), "0.1.1")).toBe("what its signature says of it was changed");
    expect(refused(content, "", read("owner.pub"), "0.1.0")).toContain("no minisign");
  });
});
