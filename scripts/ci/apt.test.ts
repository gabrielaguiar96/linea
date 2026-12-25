import { afterAll, describe, expect, setDefaultTimeout, test } from "bun:test";
import { chmodSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

const ROOT = join(import.meta.dir, "../..");
const WORKFLOWS = join(ROOT, ".github/workflows");

test("the_workflows_install_packages_by_the_script_alone", () => {
  const texts = readdirSync(WORKFLOWS).map((file) => [file, readFileSync(join(WORKFLOWS, file), "utf8")]);
  expect(texts.filter(([, text]) => /\bapt(-get|itude)?\s+(-\S+\s+)*(update|install|upgrade)\b/.test(text)).map(([file]) => file)).toEqual([]);
  expect(texts.filter(([, text]) => text.includes("scripts/ci/apt.sh")).length).toBeGreaterThan(0);
  // One that runs only for some files runs for the script's too: once in each of its lists.
  const lists = (text: string) => text.match(/^ {4}paths:$/gm)?.length ?? 0;
  const packages = ["packages.yml", "update-e2e.yml"]; // called by package.yml, which has the list
  const callers = texts.filter(([file, text]) => file === "package.yml" || (text.includes("scripts/ci/apt.sh") && !packages.includes(file)));
  for (const [file, text] of callers) expect([file, text.match(/^ {6}- scripts\/ci\/\*\*$/gm)?.length ?? 0]).toEqual([file, lists(text)]);
});

// The system's own commands are stand-ins here, first in the PATH: each writes down how it was called. Windows has no apt, and
// the Mac's `sed` is another.
describe.if(process.platform === "linux")("apt.sh", () => {
  const dir = mkdtempSync(join(tmpdir(), "linea-apt-"));
  afterAll(() => rmSync(dir, { recursive: true, force: true }));
  const [list, calls] = [join(dir, "mirrors.txt"), join(dir, "calls")];
  const stand = (name: string, body: string) => {
    writeFileSync(join(dir, name), `#!/bin/sh\n${body}\n`);
    chmodSync(join(dir, name), 0o755);
  };
  stand("sudo", 'exec "$@"');
  stand("apt-get", `echo "apt-get $* [$(grep -c azure '${list}' 2>/dev/null)]" >> '${calls}'\ncase " $* " in *" $FAILS "*) exit 100;; esac`);
  // Its time over (28), it still says what came.
  stand("curl", `echo "curl $*" >> '${calls}'\nprintf %s "$GIVES"\nexit "$ENDS"`);

  const AZURE = "http://azure.archive.ubuntu.com/ubuntu/\tpriority:1\n";
  const OTHERS = "http://archive.ubuntu.com/ubuntu/\tpriority:2\nhttp://security.ubuntu.com/ubuntu/\tpriority:3\n";
  const OPTIONS = "-o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 -o Acquire::Retries=3";
  /** The list as it is left, the calls of apt-get with how many mirrors of Azure's there were at each, and those of curl. */
  const run = (mirrors: string | null, { gives = "", ends = 0, fails = "nothing" } = {}) => {
    for (const file of [list, calls]) rmSync(file, { force: true });
    if (mirrors !== null) writeFileSync(list, mirrors);
    const env = { ...process.env, PATH: `${dir}:${process.env.PATH}`, LINEA_APT_MIRRORS: list, GIVES: gives, ENDS: `${ends}`, FAILS: fails };
    const { exitCode } = Bun.spawnSync(["bash", join(import.meta.dir, "apt.sh"), "libone-dev", "two"], { env, stdout: "pipe", stderr: "pipe" });
    const said = readFileSync(calls, "utf8").trim().split("\n");
    return { exitCode, left: mirrors === null ? null : readFileSync(list, "utf8"), apt: said.filter((call) => call.startsWith("apt-get")), measured: said.filter((call) => call.startsWith("curl")).length };
  };
  const both = (azures: string) => [`apt-get ${OPTIONS} update [${azures}]`, `apt-get ${OPTIONS} install -y libone-dev two [${azures}]`];

  test("a_fast_mirror_stays", () => {
    for (const gives of ["2000000", "61234567.891"]) expect(run(AZURE + OTHERS, { gives })).toEqual({ exitCode: 0, left: AZURE + OTHERS, apt: both("1"), measured: 1 });
  });

  test("a_slow_one_is_gone_before_anything_comes_from_it", () => {
    // As measured in the jobs that ran out of time, one that gave nothing, and one whose name is not even known.
    for (const [gives, ends] of [["564000", 28], ["91500.25", 28], ["1999999", 0], ["0", 28], ["", 6]] as const) {
      expect(run(AZURE + OTHERS, { gives, ends })).toEqual({ exitCode: 0, left: OTHERS, apt: both("0"), measured: 2 });
    }
  });

  test("mirrors_with_no_choice_among_them_stay", () => {
    expect(run(OTHERS)).toEqual({ exitCode: 0, left: OTHERS, apt: both("0"), measured: 0 });
    expect(run(AZURE)).toEqual({ exitCode: 0, left: AZURE, apt: both("1"), measured: 0 });
    expect(run(null)).toEqual({ exitCode: 0, left: null, apt: both(""), measured: 0 });
  });

  test("what_apt_could_not_do_fails_the_step", () => {
    const [update, install] = both("1");
    expect(run(AZURE + OTHERS, { gives: "9000000", fails: "update" })).toMatchObject({ exitCode: 100, apt: [update] });
    expect(run(AZURE + OTHERS, { gives: "9000000", fails: "install" })).toMatchObject({ exitCode: 100, apt: [update, install] });
  });
});
