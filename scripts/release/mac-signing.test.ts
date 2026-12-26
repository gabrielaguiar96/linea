import { afterEach, beforeEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

const SECRETS = { APPLE_CERTIFICATE: "YQ==", APPLE_CERTIFICATE_PASSWORD: "b", APPLE_SIGNING_IDENTITY: "Developer ID Application: c", APPLE_API_ISSUER: "d", APPLE_API_KEY: "e", APPLE_API_KEY_P8: "the key\nof two lines" };

describe.skipIf(process.platform === "win32")("the Mac's signature", () => {
  let dir: string;
  let bin: string;
  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), "linea-signing-"));
    bin = join(dir, "bin");
    mkdirSync(bin);
  });
  afterEach(() => rmSync(dir, { recursive: true, force: true }));

  const run = (command: string[], env: Record<string, string> = {}) => {
    const { exitCode: code, stdout, stderr } = Bun.spawnSync(command, { env: { PATH: `${bin}:${process.env.PATH}`, TMPDIR: dir, GITHUB_ENV: join(dir, "env"), ...env } });
    return { code, out: stdout.toString(), said: stderr.toString() };
  };
  const script = (name: string) => join(import.meta.dir, name);
  const sign = (mode: string, env: Record<string, string>) => run(["sh", script("mac-signing.sh"), mode], env);
  /** A program of the system that only writes down how it was called, and then does `body`. */
  const stub = (name: string, body = "") => {
    writeFileSync(join(bin, name), `#!/bin/sh\necho "${name} $*" >> "${dir}/calls"\n${body}\n`);
    chmodSync(join(bin, name), 0o755);
  };
  const calls = () => (existsSync(join(dir, "calls")) ? readFileSync(join(dir, "calls"), "utf8").trim().split("\n") : []);

  test("adhoc_is_refused_with_apple_secrets", () => {
    expect(sign("adhoc", {})).toMatchObject({ code: 0, said: "" });
    expect(readFileSync(join(dir, "env"), "utf8")).toBe("LINEA_MAC_SIGNING=adhoc\n");
    // GitHub gives a secret that does not exist as an empty text.
    expect(sign("adhoc", { APPLE_API_KEY: "" }).code).toBe(0);
    for (const name of Object.keys(SECRETS)) expect(sign("adhoc", { [name]: "x" })).toMatchObject({ code: 1, said: `mac-signing: adhoc, and ${name} is set\n` });
  });

  // Signed and not notarized, a release would look finished and not open.
  test("developer_id_wants_every_apple_secret", () => {
    for (const name of Object.keys(SECRETS)) expect(sign("developer-id", { ...SECRETS, [name]: "" })).toMatchObject({ code: 1, said: `mac-signing: developer-id, and ${name} is not set\n` });
    expect(existsSync(join(dir, "env"))).toBe(false);
    expect(sign("developer-id", SECRETS)).toMatchObject({ code: 0, said: "" });
    expect(readFileSync(join(dir, "env"), "utf8")).toBe("LINEA_MAC_SIGNING=developer-id\n");
  });

  test("an_unknown_mode_is_refused", () => {
    for (const mode of ["", "Adhoc", "none"]) expect(sign(mode, {}).said).toBe("mac-signing: set the repository variable LINEA_MAC_SIGNING to adhoc or developer-id\n");
  });

  const apple = (env: Record<string, string>, words: string) => run(["sh", script("with-apple.sh"), "sh", "-c", words], env);

  test("a_command_signed_ad_hoc_has_nothing_of_apples_not_even_empty", () => {
    const empty = Object.fromEntries(Object.keys(SECRETS).map((name) => [name, ""]));
    expect(apple(empty, "env | grep -c ^APPLE_; exit 3")).toMatchObject({ code: 3, out: "0\n" });
    expect(apple({ ...SECRETS, LINEA_MAC_SIGNING: "adhoc" }, "env | grep -c ^APPLE_").out).toBe("0\n");
  });

  test("a_command_signed_with_the_developer_id_has_the_key_in_a_file_that_goes_after_it", () => {
    const env = { ...SECRETS, LINEA_MAC_SIGNING: "developer-id" };
    const { code, out } = apple(env, 'echo "$APPLE_SIGNING_IDENTITY [${APPLE_API_KEY_P8:-}]"; cat "$APPLE_API_KEY_PATH"; echo "$APPLE_API_KEY_PATH"; exit 7');
    const [first, one, two, path] = out.split("\n");
    expect([code, first, one, two]).toEqual([7, "Developer ID Application: c []", "the key", "of two lines"]);
    expect(existsSync(path)).toBe(false);
  });

  const notarize = (answer: string, xcrun = "") => {
    for (const name of ["codesign", "security"]) stub(name);
    stub("xcrun", `${xcrun}
case "$*" in "notarytool submit"*) echo '${answer}' ;; "notarytool log"*) echo "why not" ;; esac`);
    return run(["sh", script("notarize-dmg.sh"), "Linea.dmg"], { ...SECRETS, APPLE_API_KEY_PATH: "key.p8", LINEA_STAPLE_WAIT: "0" });
  };

  // (`plutil`, which reads Apple's answer, is macOS's.)
  test.skipIf(process.platform !== "darwin")("the_dmg_is_signed_then_seen_by_apple_then_stapled", () => {
    expect(notarize('{"id":"1","status":"Accepted"}').code).toBe(0);
    const did = calls();
    const at = (start: string) => did.findIndex((call) => call.startsWith(start));
    expect(did[at("codesign")]).toContain("--timestamp --sign Developer ID Application: c");
    expect(at("codesign")).toBeLessThan(at("xcrun notarytool submit Linea.dmg --wait"));
    expect(at("xcrun notarytool submit")).toBeLessThan(at("xcrun stapler staple Linea.dmg"));
    expect(at("security delete-keychain")).toBe(did.length - 1);
    expect(readdirSync(dir).sort()).toEqual(["bin", "calls"]);
  });

  test.skipIf(process.platform !== "darwin")("apples_word_is_waited_for_and_not_for_ever", () => {
    const comes = (after: number) => notarize('{"id":"1","status":"Accepted"}', `[ "$1" != stapler ] || [ "$(grep -c "xcrun stapler" "${dir}/calls")" -gt ${after} ] || exit 65`);
    expect(comes(2).code).toBe(0);
    rmSync(join(dir, "calls"));
    expect(comes(99)).toMatchObject({ code: 1, said: "notarize-dmg: Apple accepted it, and its word did not come\n" });
  });

  test.skipIf(process.platform !== "darwin")("a_dmg_apple_refuses_is_not_stapled_and_says_why", () => {
    const { code, said } = notarize('{"id":"1","status":"Invalid"}');
    expect([code, said]).toEqual([1, "why not\nnotarize-dmg: Apple says Invalid (its reasons above)\n"]);
    expect(calls().some((call) => call.includes("stapler"))).toBe(false);
  });

  describe.skipIf(process.platform !== "darwin")("the owner's", () => {
    const ISSUER = "01234567-89ab-cdef-0123-456789abcdef";
    const owner = (...words: string[]) => run(["bash", script("owner-apple.sh"), ...words], { LINEA_APPLE_DIR: join(dir, "apple"), GH_REPO: "o/r" });
    const openssl = (...words: string[]) => expect(run(["/usr/bin/openssl", ...words]).code).toBe(0);
    /** A certificate for the owner's request, as Apple gives it (`by`: from its own, or from another), and what else `keep` wants. */
    const certificate = (name: string, by = "ca") => {
      for (const ca of ["ca", "other"]) {
        openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", join(dir, `${ca}.key`), "-subj", `/CN=${ca}`, "-days", "2", "-out", join(dir, `${ca}.pem`));
      }
      openssl("x509", "-in", join(dir, "ca.pem"), "-outform", "DER", "-out", join(dir, "ca.cer"));
      openssl("req", "-utf8", "-new", "-key", join(dir, "apple/developer-id.key"), "-subj", `/CN=${name}`, "-out", join(dir, "given.csr"));
      openssl("x509", "-req", "-in", join(dir, "given.csr"), "-CA", join(dir, `${by}.pem`), "-CAkey", join(dir, `${by}.key`), "-set_serial", "7", "-days", "2", "-outform", "DER", "-out", join(dir, "given.cer"));
      openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", join(dir, "ec.key"));
      openssl("pkcs8", "-topk8", "-nocrypt", "-in", join(dir, "ec.key"), "-out", join(dir, "key.p8"));
      stub("xcrun");
      stub("curl", `cp "${dir}/ca.cer" "$4"`);
      stub("gh", `case "$1" in secret) cat > "${dir}/secret-$3" ;; esac`);
      return ["keep", join(dir, "given.cer"), join(dir, "key.p8"), "ABCDE12345", ISSUER];
    };
    const secret = (name: string) => readFileSync(join(dir, `secret-${name}`), "utf8");

    test("what_apple_gives_goes_to_the_secrets_and_the_mode_changes_last", () => {
      expect(owner("request").code).toBe(0);
      expect(owner("request").said).toContain("already; nothing was changed");
      const words = certificate("Developer ID Application: José Ninguém (TEAM123456)");
      const { code, out, said } = owner(...words);
      expect({ code, said }).toEqual({ code: 0, said: "" });
      expect(secret("APPLE_SIGNING_IDENTITY")).toBe("Developer ID Application: José Ninguém (TEAM123456)");
      expect([secret("APPLE_API_ISSUER"), secret("APPLE_API_KEY"), secret("APPLE_API_KEY_P8")]).toEqual([ISSUER, "ABCDE12345", readFileSync(join(dir, "key.p8"), "utf8")]);
      writeFileSync(join(dir, "back.p12"), Buffer.from(secret("APPLE_CERTIFICATE"), "base64"));
      const back = run(["/usr/bin/openssl", "pkcs12", "-in", join(dir, "back.p12"), "-nodes", "-passin", `pass:${secret("APPLE_CERTIFICATE_PASSWORD")}`]);
      expect([back.out.match(/BEGIN CERTIFICATE/g)?.length, back.out.match(/BEGIN (RSA )?PRIVATE KEY/g)?.length]).toEqual([2, 1]);
      expect(calls().at(-1)).toBe("gh variable set LINEA_MAC_SIGNING -R o/r --body developer-id");
      expect(out).not.toContain(secret("APPLE_CERTIFICATE_PASSWORD"));
    });

    test("what_would_fail_at_the_release_changes_nothing", () => {
      const NAME = "Developer ID Application: x (TEAM123456)";
      const changed = () => calls().filter((call) => /^gh (secret|variable) set/.test(call));
      owner("request");
      expect(owner(...certificate("Apple Development: x")).said).toContain("not a Developer ID Application");
      expect(owner(...certificate(NAME, "other")).said).toContain("not given by Apple's Developer ID authority");
      const words = certificate(NAME);
      expect(owner(...words.map((word) => (word.endsWith(".p8") ? join(dir, "apple/developer-id.key") : word))).said).toContain("not the key App Store Connect gives");
      stub("xcrun", "exit 1");
      expect(owner(...words).said).toContain("Apple does not take that key");
      expect(changed()).toEqual([]);
    });

    test("stopped_halfway_it_says_so", () => {
      owner("request");
      const words = certificate("Developer ID Application: x (TEAM123456)");
      stub("gh", 'case "$*" in "secret list"*) ;; *APPLE_API_ISSUER*) exit 1 ;; *) cat >/dev/null ;; esac');
      const { code, said } = owner(...words);
      expect([code, said]).toEqual([1, "owner-apple: stopped halfway, and o/r makes no release of the Mac's until this is run again\n"]);
    });
  });
});
