import { afterEach, beforeEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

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

  // Signed and not notarized, a release would look finished and not open.
  test("mac_signing_refuses_developer_id_until_there_is_a_notarization", () => {
    for (const env of [{}, SECRETS]) expect(sign("developer-id", env)).toEqual({ code: 1, said: "mac-signing: developer-id waits for the notarization (Task 8 of the packaging plan)\n" });
  });

  test("mac_signing_refuses_an_unknown_mode", () => {
    for (const mode of ["", "Adhoc", "none"]) expect(sign(mode, {}).said).toBe("mac-signing: set the repository variable LINEA_MAC_SIGNING to adhoc or developer-id\n");
  });
});
