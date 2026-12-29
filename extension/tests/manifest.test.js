import { expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { contentScripts, manifest } from "./page.js";

const HERE = join(import.meta.dir, "..");
const read = (file) => readFileSync(join(HERE, file), "utf8");
const YOUTUBE = ["https://www.youtube.com/*", "https://music.youtube.com/*"];

test("permissions_are_exactly_the_allowed_ones", () => {
  expect(manifest.permissions).toEqual(["scripting", "storage"]);
  for (const more of ["optional_permissions", "optional_host_permissions", "externally_connectable", "web_accessible_resources"]) expect(manifest[more]).toBeUndefined();
});

test("hosts_are_only_youtube_and_the_bridge", () => {
  expect(manifest.host_permissions).toEqual([...YOUTUBE, "http://127.0.0.1:17931/*"]);
  for (const { matches } of contentScripts) expect(matches).toEqual(YOUTUBE);
  // The port is written in three places, one of them the app's.
  expect(readFileSync(join(HERE, "../src-tauri/src/bridge/security.rs"), "utf8")).toContain("BRIDGE_PORT: u16 = 17931;");
  expect(read("background.js")).toContain('"http://127.0.0.1:17931/v1/"');
});

test("no_script_of_the_manifests_runs_before_the_person_is_asked", () => expect(manifest.content_scripts).toBeUndefined());

test("the_letters_are_the_apps_own", () => {
  const [ours, theirs] = ["fonts/inter-variable-latin.woff2", "../public/fonts/inter-variable-latin.woff2"].map((file) => readFileSync(join(HERE, file)));
  expect(ours.equals(theirs)).toBe(true);
});

test("every_file_of_the_manifest_exists", () => {
  const files = [manifest.background.service_worker, manifest.options_ui.page, manifest.action.default_popup, ...Object.values(manifest.icons), ...contentScripts.flatMap(({ js }) => js)];
  for (const file of files) expect([file, existsSync(join(HERE, file))]).toEqual([file, true]);
});

test("the_transplanted_scripts_say_where_from", () => {
  for (const file of ["provider", "player", "page-state", "video-geometry", "report", "lifecycle", "background", "options"]) {
    expect(read(`${file}.js`)).toStartWith("// Origem: lyric-overlay-plus 88cc64d6:browser-extension/");
  }
});

test("the_key_gives_the_id_the_app_answers", () => {
  const digits = createHash("sha256").update(Buffer.from(manifest.key, "base64")).digest("hex").slice(0, 32);
  const id = [...digits].map((digit) => String.fromCharCode(97 + parseInt(digit, 16))).join("");
  expect(readFileSync(join(HERE, "../src-tauri/src/bridge/security.rs"), "utf8")).toContain(`"chrome-extension://${id}"`);
});

test("both_locales_have_every_message", () => {
  const [en, pt] = ["en", "pt_BR"].map((locale) => JSON.parse(read(`_locales/${locale}/messages.json`)));
  expect(Object.keys(pt)).toEqual(Object.keys(en));
  const used = [...`${JSON.stringify(manifest)}${read("options.html")}`.matchAll(/__MSG_(\w+)__|data-message="(\w+)"/g)].map((match) => match[1] ?? match[2]);
  for (const name of [...used, "connected", "notFound", "portTaken"]) expect(Object.keys(en)).toContain(name);
  // The stores' own limits.
  for (const { name, description } of [en, pt]) expect([name.message.length <= 75, description.message.length <= 132]).toEqual([true, true]);
});

test("the_store_texts_justify_every_permission_and_name_no_other", () => {
  const asked = [...manifest.permissions, ...manifest.host_permissions].sort();
  for (const locale of ["pt-BR", "en"]) {
    const text = read(`store/listing.${locale}.md`);
    expect([...text.matchAll(/^\| `([^`]+)` \|/gm)].map((match) => match[1]).sort()).toEqual(asked);
    const { name, description } = JSON.parse(read(`_locales/${locale.replace("-", "_")}/messages.json`));
    for (const { message } of [name, description]) expect(text).toContain(`"${message}"`);
  }
  expect(read("PRIVACY.md")).toContain("http://127.0.0.1:17931");
});
