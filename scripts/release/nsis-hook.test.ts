// The Windows installer's hook (src-tauri/windows/hooks.nsh), read: what it does is verify-windows.ps1's, on a CI machine.
import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const read = (path: string) => readFileSync(join(import.meta.dir, "../..", path), "utf8").replaceAll("\r", "");
const hook = read("src-tauri/windows/hooks.nsh").replace(/^\s*;.*$/gm, "");
const macro = (name: string) => new RegExp(`!macro ${name}\\b[^\\n]*\\n([^]*?)!macroend`).exec(hook)![1];

/** The Visual C++ DLLs among those that a server of ours loads and does not ship. */
const redistOf = (source: string) => {
  const list = /WINDOWS_RUNTIME_DLLS[^=]*=\s*\[([^\]]*)\]/.exec(read(source))![1];
  return [...list.matchAll(/"([^"]+)"/g)].map((match) => match[1]).filter((dll) => /^(MSVCP|VCRUNTIME|VCOMP|CONCRT)/.test(dll));
};

test("nsis_hook_lists_the_same_dlls_as_the_sync", () => {
  const wanted = redistOf("crates/linea-sync/src/asr/mod.rs");
  expect(wanted.length).toBeGreaterThan(0);
  expect([...hook.matchAll(/\$SYSDIR\\([^"]+)"/g)].map((match) => match[1])).toEqual(wanted);
});

test("the_translator_needs_no_dll_the_hook_does_not_look_for", () => {
  for (const engine of ["llama", "opus"]) {
    const wanted = redistOf(`crates/linea-translate/src/${engine}.rs`);
    expect(wanted.length).toBeGreaterThan(0);
    for (const dll of wanted) expect(hook).toContain(`$SYSDIR\\${dll}"`);
  }
});

// Who said no to the runtime still has the lyrics: what the translator inside linea.exe needs of it is loaded as it is used.
test("linea_opens_without_the_dlls_of_the_translator_inside_it", () => {
  const build = read("src-tauri/build.rs");
  for (const dll of redistOf("crates/linea-translate/src/opus.rs")) expect(build).toContain(`cargo:rustc-link-arg-bins=/DELAYLOAD:${dll}"`);
  expect(build).toContain('cargo:rustc-link-arg-bins=delayimp.lib"');
});

test("nsis_hook_checks_the_64_bit_system_dir", () => {
  expect(hook).toContain('!include "x64.nsh"');
  const [before, inside, after] = macro("LINEA_COUNT_MISSING").split(/\$\{(?:Disable|Enable)X64FSRedirection\}/);
  expect([before.includes("$SYSDIR"), inside.includes("$SYSDIR"), after.includes("$SYSDIR")]).toEqual([false, true, false]);
  expect(hook.match(/\$SYSDIR/g)).toEqual(inside.match(/\$SYSDIR/g));
});

test("nsis_hook_elevates_and_rechecks", () => {
  expect(hook).not.toMatch(/ExecWait\b/);
  const [before, after] = macro("NSIS_HOOK_POSTINSTALL").split('ExecShellWait "runas" "$INSTDIR\\vc_redist.x64.exe"');
  for (const side of [before, after]) expect(side).toContain("!insertmacro LINEA_COUNT_MISSING");
});

test("nsis_hook_never_blocks_a_silent_install", () => {
  const boxes = hook.split("\n").filter((line) => line.includes("MessageBox"));
  expect(boxes.length).toBeGreaterThan(0);
  expect(boxes.filter((line) => !line.includes("/SD "))).toEqual([]);
});

// The updater runs the installer with /P /UPDATE: nobody is there to answer.
test("nsis_hook_asks_nothing_of_a_new_version_that_comes_by_itself", () => {
  const post = macro("NSIS_HOOK_POSTINSTALL");
  expect(post).toMatch(/\$\{If\} \$0 > 0\n  \$\{AndIf\} \$UpdateMode <> 1\n\s*ExecShellWait/);
  expect(post).toMatch(/\$\{AndIf\} \$PassiveMode <> 1\n\s*MessageBox/);
  // It goes whatever was asked.
  expect(post).toMatch(/\n  Delete "\$INSTDIR\\vc_redist\.x64\.exe"/);
});

test("uninstall_with_the_data_box_takes_the_cache", () => {
  const taken = macro("NSIS_HOOK_POSTUNINSTALL");
  expect(taken.trim()).toStartWith("${If} $DeleteAppDataCheckboxState = 1\n  ${AndIf} $UpdateMode <> 1\n");
  // The folders of ProjectDirs::from("app", "linea", "Linea"), and no other whole.
  expect([...taken.matchAll(/RMDir \/r "([^"]+)"/g)].map((match) => match[1])).toEqual(["$LOCALAPPDATA\\linea\\Linea", "$APPDATA\\linea\\Linea"]);
  expect(hook.match(/RMDir \/r/g)).toHaveLength(2);
});

test("the_redist_is_pinned", () => {
  const stage = read("scripts/release/stage-windows.ps1");
  expect(stage).toMatch(/^\$Sha256 = "[0-9a-f]{64}"$/m);
  expect(stage).toMatch(/if \(\$Actual -ne \$Sha256\) \{ throw/);
});
