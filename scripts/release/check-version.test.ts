import { expect, test } from "bun:test";
import { cargoVersion, wrongTag, wrongUpdater } from "./check-version";

test("the_tag_must_match_the_cargo_version", () => {
  expect(cargoVersion()).toMatch(/^\d+\.\d+\.\d+$/);
  expect(wrongTag("v0.1.0", "0.1.0")).toBeNull();
  for (const tag of ["v0.1.1", "v0.1.0-rc.1", "0.1.0", ""]) expect(wrongTag(tag, "0.1.0")).not.toBeNull();
  expect(wrongTag("v0.1.0-rc.1", "0.1.0-rc.1")).not.toBeNull();
});

test("a_release_whose_app_could_not_trust_the_next_one_is_refused", () => {
  const updater = { pubkey: "a key", requireSignedVersion: true, endpoints: ["https://example.com/latest.json"] };
  const whole = { bundle: { createUpdaterArtifacts: true }, plugins: { updater } };
  expect(wrongUpdater(whole)).toBeNull();
  for (const change of [{ pubkey: " " }, { pubkey: undefined }, { requireSignedVersion: false }, { requireSignedVersion: undefined }, { endpoints: [] }, { endpoints: ["http://example.com/latest.json"] }]) {
    expect(wrongUpdater({ ...whole, plugins: { updater: { ...updater, ...change } } })).not.toBeNull();
  }
  expect(wrongUpdater({ ...whole, bundle: {} })).not.toBeNull();
  expect(wrongUpdater({})).not.toBeNull();
});
