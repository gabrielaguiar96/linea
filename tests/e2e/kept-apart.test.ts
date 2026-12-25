import { expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { keptApart } from "./kept-apart";

test("only_nowhere_or_the_runs_own_config_is_apart_from_the_persons", () => {
  const config = mkdtempSync(join(tmpdir(), "linea-kept-"));
  const beside = `${config}-of-the-person`;
  try {
    for (const folder of [join(config, "page"), beside]) mkdirSync(folder);
    expect(keptApart("nowhere", undefined)).toBe(true);
    expect(keptApart({ in: join(config, "page") }, config)).toBe(true);
    expect(keptApart("store", config)).toBe(true);
    expect(keptApart({ in: beside }, config)).toBe(false);
    expect(keptApart({ in: null }, config)).toBe(false); // the system's place
    expect(keptApart(null, config)).toBe(false); // the webview did not say
    expect(keptApart({ in: join(config, "page") }, undefined)).toBe(false);
  } finally {
    for (const folder of [config, beside]) rmSync(folder, { recursive: true, force: true });
  }
});
