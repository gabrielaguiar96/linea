import { expect, test } from "bun:test";
import { inTheWay } from "./owner-mac-screen";

const clear = { records: true, locked: false, windows: [{ owner: "Linea", layer: 0 }, { owner: "Dock", layer: 20 }] };
const silence = async () => null;

test("nothing_is_opened_until_the_mac_is_ready", async () => {
  expect(await inTheWay(clear, silence, [])).toEqual([]);
  const busy = Bun.listen({ hostname: "127.0.0.1", port: 0, socket: { data() {} } });
  const all = await inTheWay({ records: false, locked: true, windows: [{ owner: "linea", layer: 3 }] }, async () => "a player", [busy.port]);
  busy.stop(true);
  expect(all.map((line) => line.split(/[ :]/)[0])).toEqual(["Give", "Unlock", "Hide", "Pause", "Close"]);
  expect(await inTheWay(clear, silence, [busy.port])).toEqual([]);
});
