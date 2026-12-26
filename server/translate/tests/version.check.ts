import { expect, test } from "vitest";
import { fingerprint, VERSION } from "../src/model";

/** The request of each version. A translation is kept with its version, so a change that leaves it as it was would leave the
 *  songs translated already as they are, and nobody would know. What `accept` takes is not in here: think of it too. */
const KNOWN: Record<number, string> = {
  1: "89fc289f64f6669d",
};

test("the version goes up with the request", async () => {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(fingerprint()));
  const now = [...new Uint8Array(digest, 0, 8)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
  expect(KNOWN[VERSION], "put VERSION up in src/model.ts, and the new request here").toBe(now);
});
