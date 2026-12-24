import { describe, expect, test } from "bun:test";
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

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

  test("appimage_bundles_gstreamer", () => {
    expect(json("src-tauri/tauri.linux.conf.json").bundle.linux.appimage.bundleMediaFramework).toBe(true);
  });

  test("one_owner_for_linux_bundle_keys", () => {
    expect(conf.bundle).not.toHaveProperty("linux");
    const others = under("scripts").filter((file) => file.endsWith(".test.ts") && file !== "scripts/release/release-config.test.ts");
    expect(others.filter((file) => read(file).includes("deb.depends"))).toEqual([]);
  });

  // tauri-build copies what these name on every `cargo build`, and fails on a file that is not there.
  test("platform_configs_reference_no_staged_files", () => {
    const tracked = new Set(Bun.spawnSync(["git", "ls-files"], { cwd: ROOT }).stdout.toString().split("\n"));
    for (const config of CONFIGS) {
      const bundle = json(`src-tauri/${config}`).bundle ?? {};
      expect(bundle).not.toHaveProperty("externalBin");
      expect(bundle.macOS ?? {}).not.toHaveProperty("frameworks");
      expect(bundle.macOS ?? {}).not.toHaveProperty("files");
      const resources = Object.keys(bundle.resources ?? {}).map((file) => file.replace(/^\.\.\//, ""));
      expect(resources.filter((file) => !tracked.has(file))).toEqual([]);
    }
  });

  // CrispASR, the mediaremote-adapter and GStreamer go inside the packages: their licenses ask for the notice with them.
  test("every_package_carries_the_licenses", () => {
    expect(conf.bundle.resources).toEqual({ "../LICENSE": "LICENSE", "../THIRD_PARTY.md": "THIRD_PARTY.md" });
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

// A binary built for the CPU of a newer Mac dies with SIGILL on an M1.
test("no_build_targets_the_build_machine_cpu", () => {
  const NATIVE = new RegExp(["-m(cpu|arch)=" + "native", "target-cpu=" + "native", String.raw`\+i8` + "mm"].join("|"));
  const files = [...under(".github/workflows"), ...under("scripts")].filter((file) => /\.(yml|sh|ps1|ts|json|toml|in)$/.test(file) && file !== "scripts/release/release-config.test.ts");
  const found = files.flatMap((file) => read(file).split("\n").filter((line) => NATIVE.test(line)).map((line) => `${file}: ${line.trim()}`));
  // The one that checks the flags says them: its comment, and the search itself.
  expect(found.filter((line) => !/^scripts\/macos\/build-crispasr\.sh: (# GGML_NATIVE=OFF: |if grep )/.test(line))).toEqual([]);
});
