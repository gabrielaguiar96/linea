import { env, evictDurableObject, reset, runInDurableObject } from "cloudflare:test";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { MONTHLY, type Gate } from "../src/gate";

const CENT = 10_000_000;
const gate = () => env.GATE.getByName("gate");
/** 0: let in. Otherwise the seconds to wait. */
const admit = async (connection: string) => {
  const admitted = await gate().admit(connection);
  return "later" in admitted ? admitted.later : 0;
};
const reserved = async (most: number) => ((await gate().reserve(most)) as { id: number }).id;

beforeEach(() => vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-31T23:00:00Z") }));
afterEach(async () => {
  vi.useRealTimers();
  await reset();
});

describe("the money of the month", () => {
  test("requests at the same time never take it past US$ 10", async () => {
    const asked = await Promise.all(Array.from({ length: 30 }, () => gate().reserve(MONTHLY / 20)));
    expect(asked.filter((one) => "id" in one)).toHaveLength(20);
    expect(asked.filter((one) => "later" in one).every((one) => "later" in one && one.later === 3_600)).toBe(true);
    expect(await gate().spentIn("2027-01")).toBe(MONTHLY);
  });

  test("what a call did not spend goes back, once", async () => {
    const id = await reserved(5 * CENT);
    await gate().settle(id, CENT);
    await gate().settle(id, CENT);
    await gate().settle(id + 7, 0);
    expect(await gate().spentIn("2027-01")).toBe(CENT);
  });

  test("one that never said its cost stays as spent, and nothing of it is lost as the object goes", async () => {
    await reserved(3 * CENT);
    await evictDurableObject(gate());
    expect(await gate().spentIn("2027-01")).toBe(3 * CENT);
  });

  test("a new month has all of it", async () => {
    await reserved(MONTHLY);
    expect(await gate().waitFor("lrclib")).toBe(3_600);
    vi.setSystemTime(new Date("2027-02-01T00:00:01Z"));
    expect(await gate().waitFor("lrclib")).toBe(0);
    expect(await gate().reserve(MONTHLY)).toHaveProperty("id");
  });

  test("a call that crosses into the next month is in both: nobody knows which one it is billed in", async () => {
    const both = async () => [await gate().spentIn("2027-01"), await gate().spentIn("2027-02")];
    vi.setSystemTime(new Date("2027-01-31T23:58:30Z"));
    const [crosses, cut, ends] = [await reserved(5 * CENT), await reserved(3 * CENT), await reserved(2 * CENT)];
    await gate().settle(ends, CENT);
    expect(await both(), "one that ended before is of its own month alone").toEqual([9 * CENT, 8 * CENT]);
    vi.setSystemTime(new Date("2027-02-01T00:00:10Z"));
    expect(await gate().reserve(MONTHLY - 8 * CENT + 1), "what is on its way is not there to spend").toHaveProperty("later");
    await gate().settle(crosses, 2 * CENT);
    expect(cut, "never told").toBeGreaterThan(0);
    expect(await both()).toEqual([6 * CENT, 5 * CENT]);
    expect(await gate().reserve(MONTHLY - 5 * CENT)).toHaveProperty("id");
  });

  test("with under a cent left no catalog is asked", async () => {
    await reserved(MONTHLY - CENT);
    expect(await gate().waitFor("netease")).toBe(0);
    await reserved(1);
    expect(await gate().waitFor("netease")).toBe(3_600);
  });
});

describe("the new songs of a connection", () => {
  test("are 40 a day, each connection its own", async () => {
    const admitted = [];
    for (let at = 0; at < 40; at += 1) admitted.push(await admit("203.0.113.7"));
    expect(admitted.every((wait) => wait === 0)).toBe(true);
    expect(await admit("203.0.113.7")).toBe(3_600);
    expect(await admit("203.0.113.8")).toBe(0);
    vi.setSystemTime(new Date("2027-02-01T00:00:01Z"));
    expect(await admit("203.0.113.7")).toBe(0);
  });

  test("are as many as the server's configuration says, and none if it says no number", async () => {
    const most = (value: unknown) => runInDurableObject(gate(), (object: Gate) => void ((object as unknown as { env: unknown }).env = { ...env, NEW_SONGS_A_DAY: value }));
    await most(2);
    for (const wait of [0, 0, 3_600]) expect(await admit("203.0.113.7")).toBe(wait);
    await most(3);
    for (const wait of [0, 3_600]) expect(await admit("203.0.113.7")).toBe(wait);
    await most(undefined);
    expect(await admit("203.0.113.8")).toBe(3_600);
  });

  test("one that came to nothing is given back, and only on its own day", async () => {
    for (let at = 0; at < 40; at += 1) await admit("203.0.113.7");
    await gate().giveBack("203.0.113.8", "2027-01-31");
    expect(await admit("203.0.113.7")).toBe(3_600);
    await gate().giveBack("203.0.113.7", "2027-01-31");
    expect([await admit("203.0.113.7"), await admit("203.0.113.7")]).toEqual([0, 3_600]);
    vi.setSystemTime(new Date("2027-02-01T00:00:01Z"));
    for (let at = 0; at < 40; at += 1) await admit("203.0.113.7");
    await gate().giveBack("203.0.113.7", "2027-01-31");
    expect(await admit("203.0.113.7")).toBeGreaterThan(0);
  });

  test("two at the same time have one place, where there is one", async () => {
    for (let at = 0; at < 39; at += 1) await admit("203.0.113.7");
    expect((await Promise.all([admit("203.0.113.7"), admit("203.0.113.7")])).sort((a, b) => a - b)).toEqual([0, 3_600]);
  });

  test("are never written, and what is held of the connection is not its address", async () => {
    await admit("203.0.113.7");
    await runInDurableObject(gate(), async (object: Gate, state) => {
      const held = [...(object as unknown as { today: { asked: Map<string, number> } }).today.asked.keys()];
      expect(held).toHaveLength(1);
      expect(held[0]).toHaveLength(32);
      expect(held[0]).not.toContain("203");
      expect([...state.storage.kv.list()]).toEqual([]);
      const rows = ["months", "reserved"].flatMap((table) => state.storage.sql.exec(`SELECT * FROM ${table}`).toArray());
      expect(rows).toEqual([]);
    });
  });
});

test("while the model is to be left alone no catalog is asked for lyrics that could not be translated", async () => {
  await gate().leaveAlone("model", 30);
  expect([await gate().waitFor("lrclib"), await gate().waitFor("netease")]).toEqual([30, 30]);
});

test("a catalog that asked for a wait is left alone for it, and the other is not", async () => {
  await gate().leaveAlone("lrclib", 30);
  expect([await gate().waitFor("lrclib"), await gate().waitFor("netease")]).toEqual([30, 0]);
  vi.setSystemTime(Date.now() + 31_000);
  expect(await gate().waitFor("lrclib")).toBe(0);
});
