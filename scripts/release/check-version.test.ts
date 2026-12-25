import { expect, test } from "bun:test";
import { cargoVersion, wrongTag } from "./check-version";

test("the_tag_must_match_the_cargo_version", () => {
  expect(cargoVersion()).toMatch(/^\d+\.\d+\.\d+$/);
  expect(wrongTag("v0.1.0", "0.1.0")).toBeNull();
  for (const tag of ["v0.1.1", "v0.1.0-rc.1", "0.1.0", ""]) expect(wrongTag(tag, "0.1.0")).not.toBeNull();
  expect(wrongTag("v0.1.0-rc.1", "0.1.0-rc.1")).not.toBeNull();
});
