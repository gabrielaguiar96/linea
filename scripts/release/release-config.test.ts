import { describe, expect, test } from "bun:test";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { wrongUpdater } from "./check-version";

const ROOT = join(import.meta.dir, "../..");
const read = (path: string) => readFileSync(join(ROOT, path), "utf8");
const json = (path: string) => JSON.parse(read(path));
/** The files under `folder`, from the root, as git names them. */
const under = (folder: string) => readdirSync(join(ROOT, folder), { recursive: true, encoding: "utf8" }).map((file) => `${folder}/${file.replaceAll("\\", "/")}`);

const CONFIGS = ["tauri.conf.json", "tauri.linux.conf.json", "tauri.windows.conf.json"];
const conf = json("src-tauri/tauri.conf.json");
const forbidden = read("scripts/release/forbidden-strings.txt").split(/\r?\n/).filter(Boolean);

describe("bundle config", () => {
  test("version_lives_in_cargo_only", () => {
    for (const config of CONFIGS) expect(json(`src-tauri/${config}`)).not.toHaveProperty("version");
    const cargo = /^version = "(\d+\.\d+\.\d+)"$/m.exec(read("src-tauri/Cargo.toml"))?.[1];
    expect(cargo).toBeDefined();
    expect(json("package.json").version).toBe(cargo);
  });

  test("identity_is_pinned", () => {
    expect([conf.identifier, conf.productName, conf.bundle.macOS.minimumSystemVersion]).toEqual(["app.linea.desktop", "Linea", "15.0"]);
  });

  // Without the codecs WebKitGTK plays no audio. libdbus is linea-media's own; the bundler adds GTK, WebKitGTK and the tray's.
  test("deb_declares_the_player_codecs", () => {
    // The least system (Ubuntu 24.04, Debian 13): the C library of the machine that builds it, and the WebKitGTK it was measured on.
    const wanted = ["libc6 (>= 2.39)", "libwebkit2gtk-4.1-0 (>= 2.52)", "gstreamer1.0-plugins-good", "gstreamer1.0-plugins-bad", "gstreamer1.0-libav", "libdbus-1-3"];
    expect(json("src-tauri/tauri.linux.conf.json").bundle.linux.deb.depends).toEqual(wanted);
  });

  // The interface's font has no Japanese, Chinese nor Korean, and a system with none draws boxes in their place. Recommended:
  // apt installs it, and whoever has another one may leave it out.
  test("deb_recommends_a_font_for_the_asian_scripts", () => {
    expect(json("src-tauri/tauri.linux.conf.json").bundle.linux.deb.recommends).toEqual(["fonts-noto-cjk"]);
  });

  test("appimage_bundles_gstreamer", () => {
    expect(json("src-tauri/tauri.linux.conf.json").bundle.linux.appimage.bundleMediaFramework).toBe(true);
  });

  // With no list the bundler takes every plugin of the machine, and the AppImage was 176 MB.
  test("every_appimage_is_made_with_the_listed_plugins", () => {
    const lines = read("scripts/release/gstreamer-plugins.txt").split(/\r?\n/).filter((line) => line && !line.startsWith("#"));
    expect(lines.filter((line) => !/^[a-z0-9]+ +\S/.test(line))).toEqual([]);
    const plugins = lines.map((line) => line.split(" ")[0]);
    expect(new Set(plugins).size).toBe(plugins.length);
    // One that decodes each format of a song or a clip, and what sounds it.
    expect(plugins).toEqual(expect.arrayContaining(["opus", "faad", "vpx", "aom", "libav", "pulseaudio"]));
    const makes = under(".github/workflows").flatMap((file) =>
      Object.values((Bun.YAML.parse(read(file)) as { jobs: Record<string, { "runs-on"?: string; steps?: { run?: string }[] }> }).jobs)
        .filter((job) => job["runs-on"]?.startsWith("ubuntu"))
        .flatMap((job) => job.steps ?? [])
        .filter(({ run }) => /--bundles \S*appimage|build-update-fixture\.sh/.test(run ?? "")),
    );
    expect(makes).toHaveLength(3);
    for (const { run } of makes) {
      expect(run).toContain('config="$(sh scripts/release/stage-linux.sh "$RUNNER_TEMP/stage")"');
      expect(run).toContain('GSTREAMER_PLUGINS_DIR="$RUNNER_TEMP/stage/gstreamer-1.0"');
    }
  });

  test("one_owner_for_linux_bundle_keys", () => {
    expect(conf.bundle).not.toHaveProperty("linux");
    const others = under("scripts").filter((file) => file.endsWith(".test.ts") && file !== "scripts/release/release-config.test.ts");
    expect(others.filter((file) => read(file).includes("deb.depends"))).toEqual([]);
  });

  // tauri-build copies what these name on every `cargo build`, and fails on a file that is not there.
  test("platform_configs_reference_no_staged_files", () => {
    for (const config of CONFIGS) {
      const bundle = json(`src-tauri/${config}`).bundle ?? {};
      expect(bundle).not.toHaveProperty("externalBin");
      expect(bundle.macOS ?? {}).not.toHaveProperty("frameworks");
      expect(bundle.macOS ?? {}).not.toHaveProperty("files");
      const resources = Object.keys(bundle.resources ?? {}).map((file) => file.replace(/^\.\.\//, ""));
      expect(resources.filter((file) => !existsSync(join(ROOT, file)) || /^(target|src-tauri\/binaries)\//.test(file))).toEqual([]);
    }
  });

  // CrispASR, the mediaremote-adapter and GStreamer go inside the packages: their licenses ask for the notice with them.
  test("every_package_carries_the_licenses", () => {
    expect(conf.bundle.resources).toEqual({ "../LICENSE": "LICENSE", "../THIRD_PARTY.md": "THIRD_PARTY.md" });
  });
});

describe("updater", () => {
  const every = readdirSync(join(ROOT, "src-tauri")).filter((file) => /^tauri.*\.json(\.in)?$/.test(file));
  /** What the test builds are given, with a key of their own. */
  const given = json("src-tauri/tauri.updater-test.conf.json.in");

  /** The public half of the owner's key (`scripts/release/owner-key.sh`), the same here and in `tauri.conf.json`. Another one
   *  in its place would leave every installed Linea without a new version. */
  const OWNER_KEY = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEFGQTdCNzFEMERENEQwQkIKUldTNzBOUU5IYmVuci9iVEE2Si9lN2R1TEhrdVIzdTQyUHpORDRPbnJxamxVdTlRLzF0SjViSUsK";

  // An app with no key to trust looks for no version (src-tauri/src/update/mod.rs).
  test("the_updater_trusts_only_the_owner_key", () => {
    expect(given.plugins.updater.pubkey).toBe("@PUBKEY@");
    for (const config of CONFIGS.filter((config) => config !== "tauri.conf.json")) {
      expect(json(`src-tauri/${config}`).plugins ?? {}).not.toHaveProperty("updater");
      expect(json(`src-tauri/${config}`).bundle ?? {}).not.toHaveProperty("createUpdaterArtifacts");
    }
    // All else is what the test builds have, which update-e2e.yml proves.
    expect(conf.plugins.updater).toEqual({ ...given.plugins.updater, pubkey: OWNER_KEY });
    expect(wrongUpdater(conf)).toBeNull();
    expect(atob(OWNER_KEY)).toMatch(/^untrusted comment: minisign public key: [0-9A-F]+\nRW[\w+/]{54}\n?$/);
  });

  test("the_updater_is_told_to_doubt", () => {
    const { requireSignedVersion, endpoints, windows } = given.plugins.updater;
    expect([requireSignedVersion, windows.installMode, given.bundle.createUpdaterArtifacts]).toEqual([true, "passive", true]);
    expect(endpoints).toEqual(["https://github.com/gabrielaguiar96/linea/releases/latest/download/latest.json"]);
  });

  test("the_release_config_allows_no_insecure_transport", () => {
    expect(every.length).toBeGreaterThan(3);
    expect(every.filter((file) => /dangerous/i.test(read(`src-tauri/${file}`)))).toEqual([]);
  });

  test("the_webview_gets_no_updater_permission", () => {
    expect(under("src-tauri/capabilities").filter((file) => read(file).includes("updater:"))).toEqual([]);
  });

  // From inside tao's callback, where `run_on_main_thread` may run what it is given, `terminate` never comes back.
  test("system_quit_goes_through_the_main_queue", () => {
    const files = under("src-tauri/src").filter((file) => file.endsWith(".rs") && /\.terminate\(/.test(read(file)));
    expect(files).toEqual(["src-tauri/src/app_exit.rs"]);
    expect(read(files[0])).toMatch(/DispatchQueue::main\(\)\.exec_async\(\|\| \{[^}]*\.terminate\(None\)/);
  });
});

describe("release guard", () => {
  function guard(...contents: string[]) {
    const dir = mkdtempSync(join(tmpdir(), "linea-guard-"));
    try {
      const files = contents.map((content, i) => {
        writeFileSync(join(dir, `linea-${i}`), content);
        return `linea-${i}`;
      });
      const run = Bun.spawnSync(["sh", join(ROOT, "scripts/release/guard.sh"), ...files], { cwd: dir });
      return { code: run.exitCode, said: run.stderr.toString() };
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  }

  test("guard_rejects_a_binary_with_a_seam", () => {
    expect(guard("\0\0xx __linea_control xx\xff")).toEqual({ code: 1, said: "guard: __linea_control in linea-0\n" });
    // Every text of the list, whichever file has it, and each is said.
    expect(guard("clean", forbidden.join("\0"))).toEqual({ code: 1, said: forbidden.map((text) => `guard: ${text} in linea-1\n`).join("") });
    expect(guard("\0a release\0")).toEqual({ code: 0, said: "" });
  });

  test("guard_never_passes_on_nothing", () => {
    expect(guard().code).toBe(2);
    expect(guard("").code).toBe(2);
  });

  // What the release reads from the environment: where its folders are, and nothing else.
  test("every_seam_is_forbidden", () => {
    const own = ["LINEA_CONFIG_DIR", "LINEA_CACHE_DIR"];
    const sources = ["src-tauri/src", ...readdirSync(join(ROOT, "crates")).map((name) => `crates/${name}/src`)].flatMap(under);
    const code = sources.filter((file) => file.endsWith(".rs") && !/\/tests?(\.rs$|\/)/.test(file));
    const seams = new Set(code.flatMap((file) => [...read(file).matchAll(/"(LINEA_[A-Z0-9_]+)"/g)].map((match) => match[1])));
    expect(seams).toContain("LINEA_YTMUSIC_URL");
    expect([...seams].filter((name) => !forbidden.includes(name) && !own.includes(name))).toEqual([]);
  });

  // The app says where its helpers are (src-tauri/src/helpers.rs), by the kind of build.
  test("libraries_read_no_environment", () => {
    const files = readdirSync(join(ROOT, "crates")).flatMap((name) => under(`crates/${name}/src`)).filter((file) => file.endsWith(".rs"));
    expect(files.filter((file) => /LINEA_(MEDIAREMOTE_DIR|CRISPASR_BIN|LLAMA_BIN)/.test(read(file)))).toEqual([]);
  });

  test("one_subscriber_in_every_build", () => {
    const files = under("src-tauri/src").filter((file) => file.endsWith(".rs") && read(file).includes("set_global_default"));
    expect(files).toEqual(["src-tauri/src/log.rs"]);
  });

  test("one_list_of_forbidden_strings", () => {
    const workflows = under(".github/workflows");
    expect(workflows.filter((file) => read(file).includes("grep -a -q"))).toEqual([]);
    expect(read(".github/workflows/ci.yml")).toContain("sh scripts/release/guard.sh target/release/linea");
  });
});

describe("release workflow", () => {
  type Job = { uses?: string; needs?: string | string[]; permissions?: Record<string, string>; with?: Record<string, unknown>; steps?: { run?: string }[] };
  const workflow = (name: string) => Bun.YAML.parse(read(`.github/workflows/${name}.yml`)) as { permissions?: Record<string, string>; jobs: Record<string, Job> };
  const said = (job: Job) => (job.steps ?? []).map((step) => step.run ?? "").join("\n");

  test("release_runs_the_guard_on_every_package", () => {
    const { packages } = workflow("release").jobs;
    expect([packages.uses, packages.with]).toEqual(["./.github/workflows/packages.yml", { release: true }]);
    const { jobs } = workflow("packages");
    for (const [job, script] of [["package-macos", "verify-macos.sh"], ["package-linux", "verify-linux.sh"], ["package-windows", "verify-windows.ps1"]]) {
      expect(said(jobs[job])).toContain(`scripts/release/${script}`);
      expect(read(`scripts/release/${script}`)).toContain("guard.sh");
    }
  });

  test("only_the_draft_may_write_and_only_it_is_a_release", () => {
    for (const file of under(".github/workflows")) {
      const { permissions, jobs } = workflow(file.replace(/^.*\/(.*)\.yml$/, "$1"));
      expect([file, permissions?.contents]).toEqual([file, "read"]);
      for (const [name, job] of Object.entries(jobs)) {
        const draft = file.endsWith("/release.yml") && name === "publish";
        expect([file, name, job.permissions?.contents === "write"]).toEqual([file, name, draft]);
        expect([file, name, said(job).includes("gh release")]).toEqual([file, name, draft]);
      }
    }
    const { publish } = workflow("release").jobs;
    expect(said(publish)).toMatch(/assemble\.sh packages release .*\n\s*bun scripts\/release\/trusted\.ts release "\$VERSION"\n\s*gh release create "\$TAG" --draft --verify-tag/);
    expect(publish.needs).toEqual(["check", "packages", "update"]);
  });

  // The steps after a build run the app, its tests and what they download.
  test("the_key_is_given_to_the_release_build_alone", () => {
    for (const file of under(".github/workflows")) expect([file, /TAURI_SIGNING_PRIVATE_KEY\w*=|signing-env/.test(read(file))]).toEqual([file, false]);
    const { jobs } = workflow("packages");
    const steps = Object.values(jobs).flatMap((job) => job.steps ?? []) as { run?: string; env?: Record<string, string> }[];
    const keyed = steps.filter((step) => step.env && "KEY" in step.env);
    expect(keyed).toHaveLength(3);
    for (const { run } of keyed) expect(run).toMatch(/bash scripts\/release\/signed\.sh "\$\{\{ inputs\.release \}\}" "\$RUNNER_TEMP\/updater" bunx tauri build /);
    // Nor is a build with the control CLI ever signed as a version to install.
    const control = steps.flatMap(({ run }) => run?.split("\n") ?? []).filter((line) => /tauri build .*--features control/.test(line));
    expect(control).toHaveLength(2);
    for (const line of control) expect(line).toContain(`--config '{"bundle":{"createUpdaterArtifacts":false}}'`);
  });

  // A pull request signs with a key of its own; the repository's is given to the release alone.
  test("a_pull_request_never_has_the_owners_key", () => {
    expect(read(".github/workflows/package.yml")).not.toContain("secrets");
    expect(read(".github/workflows/update-e2e.yml")).not.toContain("secrets");
  });

  test("apples_secrets_are_given_to_the_steps_that_sign_alone", () => {
    const { jobs } = workflow("packages");
    const steps = Object.values(jobs).flatMap((job) => job.steps ?? []) as { run?: string; env?: Record<string, string> }[];
    const given = steps.filter(({ env }) => Object.keys(env ?? {}).some((name) => name.startsWith("APPLE_")));
    // The check of the mode; the app; its .dmg.
    expect(given.map(({ run }) => /mac-signing\.sh|with-apple\.sh bash scripts\/release\/signed\.sh|with-apple\.sh sh scripts\/release\/notarize-dmg\.sh/.exec(run ?? "")?.[0])).toEqual([
      "mac-signing.sh",
      "with-apple.sh bash scripts/release/signed.sh",
      "with-apple.sh sh scripts/release/notarize-dmg.sh",
    ]);
    // What every other build is signed with: none of them has the certificate.
    expect(json("src-tauri/tauri.bundle-macos.conf.json.in").bundle.macOS.signingIdentity).toBe("-");
  });
});

// A binary built for the CPU of a newer Mac dies with SIGILL on an M1.
test("no_build_targets_the_build_machine_cpu", () => {
  const NATIVE = new RegExp(["-m(cpu|arch)=" + "native", "target-cpu=" + "native", String.raw`\+i8` + "mm"].join("|"));
  const files = [...under(".github/workflows"), ...under("scripts")].filter((file) => /\.(yml|sh|ps1|ts|json|toml|in)$/.test(file) && file !== "scripts/release/release-config.test.ts");
  const found = files.flatMap((file) => read(file).split("\n").filter((line) => NATIVE.test(line)).map((line) => `${file}: ${line.trim()}`));
  // The one that checks the flags says them: its comment, and the search itself.
  expect(found.filter((line) => !/^scripts\/macos\/build-crispasr\.sh: (# GGML_NATIVE=OFF: |if grep )/.test(line))).toEqual([]);
});
