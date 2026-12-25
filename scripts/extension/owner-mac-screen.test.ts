import { expect, test } from "bun:test";
import { inTheWay, playingBy } from "./owner-mac-screen";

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

test("what_plays_is_what_the_system_answered_last_and_no_answer_is_no_silence", () => {
  const line = (answered: boolean, playing?: boolean) => JSON.stringify({ wallMs: 1, answered, nowPlaying: playing === undefined ? null : { source: "a player", playing } });
  expect(playingBy(`${line(false)}\n${line(true)}\n${line(true, true)}\n`)).toBe("a player");
  expect(playingBy(`${line(false)}\n${line(true, false)}\n`)).toBeNull();
  expect(playingBy(`${line(false)}\n${line(true)}\n`)).toBeNull();
  for (const said of ["", "\n", `${line(false)}\n`]) expect(() => playingBy(said)).toThrow("did not say");
});
