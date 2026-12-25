import { expect, test } from "bun:test";
import { existsSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { gone } from "../media/cdp";
import { mayOpen } from "./harness";

test("a_window_opens_only_where_nobody_sees_it_or_somebody_said_so", () => {
  expect(mayOpen({}, "darwin")).toBe(false);
  expect(mayOpen({ DISPLAY: ":0" }, "linux")).toBe(false);
  expect(mayOpen({ LINEA_HEADLESS: "1", DISPLAY: ":0", XVFB_DISPLAY: ":99" }, "linux")).toBe(false);
  expect(mayOpen({ LINEA_HEADLESS: "1", DISPLAY: ":99", XVFB_DISPLAY: ":99" }, "linux")).toBe(true);
  expect(mayOpen({ LINEA_HEADLESS: "1", DISPLAY: ":99", XVFB_DISPLAY: ":99" }, "darwin")).toBe(false);
  expect(mayOpen({ CI: "true" }, "darwin")).toBe(true);
  expect(mayOpen({ LINEA_ALLOW_WINDOWS: "1" }, "darwin")).toBe(true);
});

// A folder somebody is in stays there on Windows alone.
test.if(process.platform === "win32")("a_browsers_folder_still_in_use_goes_once_it_is_let_go", async () => {
  const folder = mkdtempSync(join(tmpdir(), "linea-held-"));
  const holds = Bun.spawn([process.execPath, "-e", `console.log("held"); setTimeout(() => {}, 1500)`], { cwd: folder, stdin: "ignore", stdout: "pipe", stderr: "inherit" });
  await holds.stdout.getReader().read();
  await expect(gone(folder, 0)).rejects.toThrow("EBUSY");
  await gone(folder);
  expect([holds.exitCode, existsSync(folder)]).toEqual([0, false]);
}, 20_000);
