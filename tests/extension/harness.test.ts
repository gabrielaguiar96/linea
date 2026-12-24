import { expect, test } from "bun:test";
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
