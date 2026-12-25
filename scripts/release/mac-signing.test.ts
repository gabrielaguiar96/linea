import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const SECRETS = { APPLE_CERTIFICATE: "a", APPLE_CERTIFICATE_PASSWORD: "b", APPLE_SIGNING_IDENTITY: "c", APPLE_API_ISSUER: "d", APPLE_API_KEY: "e", APPLE_API_KEY_P8: "the key\nof two lines" };

describe.skipIf(process.platform === "win32")("mac-signing.sh", () => {
  let dir: string;
  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), "linea-signing-"));
  });
  afterEach(() => rmSync(dir, { recursive: true, force: true }));

  const sign = (mode: string, env: Record<string, string>) => {
    const run = Bun.spawnSync(["sh", join(import.meta.dir, "mac-signing.sh"), mode], { env: { PATH: process.env.PATH!, RUNNER_TEMP: dir, GITHUB_ENV: join(dir, "env"), ...env } });
    return { code: run.exitCode, said: run.stderr.toString() };
  };

  test("mac_signing_refuses_adhoc_with_apple_secrets", () => {
    expect(sign("adhoc", {})).toEqual({ code: 0, said: "" });
    // GitHub gives a secret that does not exist as an empty text.
    expect(sign("adhoc", { APPLE_API_KEY: "" }).code).toBe(0);
    for (const name of Object.keys(SECRETS)) expect(sign("adhoc", { [name]: "x" })).toEqual({ code: 1, said: `mac-signing: adhoc, and ${name} is set\n` });
  });

  test("mac_signing_refuses_developer_id_without_its_secrets", () => {
    for (const name of Object.keys(SECRETS)) expect(sign("developer-id", { ...SECRETS, [name]: "" })).toEqual({ code: 1, said: `mac-signing: developer-id needs ${name}\n` });
    expect(sign("developer-id", SECRETS)).toEqual({ code: 0, said: "" });
    const key = join(dir, "AuthKey.p8");
    expect(readFileSync(join(dir, "env"), "utf8")).toBe(`APPLE_API_KEY_PATH=${key}\n`);
    expect([readFileSync(key, "utf8"), statSync(key).mode & 0o777]).toEqual([`${SECRETS.APPLE_API_KEY_P8}\n`, 0o600]);
  });

  test("mac_signing_refuses_an_unknown_mode", () => {
    for (const mode of ["", "Adhoc", "none"]) expect(sign(mode, {}).said).toBe("mac-signing: set the repository variable LINEA_MAC_SIGNING to adhoc or developer-id\n");
  });
});
