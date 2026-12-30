// The song's rules (song.js) alone: where a song may be, met by everything the player may show and say, and by every
// command. Each row of a table is one song; each cell says the phase it goes to, the state that is told, what is
// wrong with it, and what the player is told to do.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const [UNSTARTED, ENDED, PLAYING, PAUSED, BUFFERING, CUED] = [-1, 0, 1, 2, 3, 5];
const { step, tell } = new Function(`${readFileSync(join(import.meta.dir, "song.js"), "utf8")}; return { step, tell };`)() as {
  step: (was: State, event: object, see: See, at: number) => State & { asks: [string, unknown?][] };
  tell: (song: any, at: number) => { song: any; again: string | null; gaveUp: string | null };
};

interface State {
  has: string | null;
  song: any;
}
type See = typeof NOTHING;
const NOTHING = {
  id: "",
  state: UNSTARTED,
  timeS: 0,
  durationS: 0,
  rate: 1,
  title: null as string | null,
  author: null as string | null,
  code: null as string | null,
  status: null as string | null,
  about: null as string | null,
  clip: null as boolean | null,
  picture: null as [number, number] | null,
  frames: 0 as number | null,
  cut: false,
  ad: null as { playing: boolean; ready: boolean; timeS: number } | null,
  opening: false,
};
const of = (id: string, state: number, more: Partial<See> = {}): See => ({ ...NOTHING, id, state, timeS: state === UNSTARTED || state === CUED ? 0 : 7, durationS: 20, title: `title of ${id}`, status: "OK", about: id, clip: true, ...more });
const AD = { playing: true, ready: true, timeS: 1 };

/** What the player may show. Linea's song is A, X is what was there before it, P is a song of the page's. */
const SHOWS: Record<string, See> = {
  nothing: NOTHING,
  "A -1": of("A", UNSTARTED),
  "A 3": of("A", BUFFERING),
  "A 1": of("A", PLAYING),
  "A 2": of("A", PAUSED),
  "A 5": of("A", CUED),
  "A cut": of("A", PLAYING, { cut: true, timeS: 0 }),
  "A ad cut": of("A", UNSTARTED, { cut: true, ad: { playing: true, ready: true, timeS: 0 } }),
  "A 0": of("A", ENDED, { timeS: 20 }),
  "A bad": of("A", UNSTARTED, { code: "auth", status: "ERROR" }),
  "A refused": of("A", UNSTARTED, { code: "ump.spsrejectfailure" }),
  "A ad": of("A", UNSTARTED, { ad: AD }),
  "A ad held": of("A", UNSTARTED, { ad: { playing: false, ready: true, timeS: 0 } }),
  "ad's id": of("adx", UNSTARTED, { ad: AD, about: null }),
  "ad's id held": of("adx", UNSTARTED, { ad: { playing: false, ready: true, timeS: 0 }, about: null }),
  "ad's id, of A": of("adx", UNSTARTED, { ad: AD, about: "A" }),
  "ad's id, of P": of("adx", UNSTARTED, { ad: AD, about: "P" }),
  "X 1": of("X", PLAYING),
  "X ad": of("X", UNSTARTED, { ad: AD }),
  "P 5": of("P", CUED),
  "P 1": of("P", PLAYING),
  "P ad": of("P", UNSTARTED, { ad: AD }),
};
const COMMANDS: Record<string, object> = { play: { play: {} }, pause: { pause: {} }, seek: { seek: { atS: 9 } }, stop: { stop: {} }, again: { again: { loadId: 1 } }, renew: { renew: {} } };
const load = (play = true, id = "A", atS = 4) => ({ load: { id, play, atS, loadId: 1 } });

/** Steps from nothing, 1 s from one to the next unless told. */
const after = (...steps: [event: object, show: string, ms?: number][]) => {
  let [state, at]: [State, number] = [{ has: null, song: null }, 1_000_000];
  for (const [event, show, ms = 1_000] of steps) state = step(state, event, SHOWS[show], (at += ms));
  return { state: { has: state.has, song: state.song } as State, at };
};
/** Where a song may be. */
const SONGS: Record<string, ReturnType<typeof after>> = {
  none: after([{}, "X 1"]),
  asked: after([load(), "X 1"]),
  "asked, A again": after([load(), "A 1"]),
  "asked to wait": after([load(false), "X 1"]),
  playing: after([load(), "X 1"], [{}, "A 1"]),
  paused: after([load(), "X 1"], [{}, "A 1"], [{ pause: {} }, "A 1"], [{}, "A 2"]),
  "in an ad": after([load(), "X 1"], [{}, "A 3", 60], [{}, "A ad"]),
  "ad paused": after([load(), "X 1"], [{}, "A ad", 60], [{ pause: {} }, "A ad"]),
  lost: after([load(), "X 1"], [{}, "A 1"], [{}, "P 5"]),
  ended: after([load(), "X 1"], [{}, "A 1"], [{}, "A 0"]),
  failed: after([load(), "X 1"], [{}, "A bad"]),
};

const cell = (song: string, event: object, see: See, ms: number) => {
  const { state, at } = SONGS[song];
  const { asks, ...next } = step(structuredClone(state), event, see, at + ms);
  const told = tell(next.song, at + ms);
  const said = next.song ? [next.song.phase, told.song.state + (told.song.ad ? " ad" : ""), next.song.wrong ? `${next.song.wrong.why}?` : null].filter((part) => part !== null).join(" ") : "none";
  return [said, ...asks.map(([name, arg]) => (name === "load" ? `${(arg as any).play ? "load" : "cue"} at ${(arg as any).atS}` : name))].join(" → ");
};
const table = (columns: Record<string, (song: string) => string>) =>
  Object.fromEntries(Object.keys(SONGS).map((song) => [song, Object.fromEntries(Object.entries(columns).map(([name, of]) => [name, of(song)]))]));

/** What each song makes of everything the player may show, `ms` after its last step. */
const readings = (ms: number, event = {}) => table(Object.fromEntries(Object.entries(SHOWS).map(([name, see]) => [name, (song) => cell(song, event, see, ms)])));

describe("tables", () => {
  test("a_reading_a_moment_after", () => {
    expect(readings(100)).toMatchInlineSnapshot(`
      {
        "ad paused": {
          "A -1": "on -1",
          "A 0": "ended 0 → stop",
          "A 1": "on 1 → pause",
          "A 2": "on 2",
          "A 3": "on 3",
          "A 5": "on 5",
          "A ad": "on 1 ad",
          "A ad cut": "on 2 ad",
          "A ad held": "on 2 ad",
          "A bad": "failed -1 → stop",
          "A cut": "on 2",
          "A refused": "on -1 refused?",
          "P 1": "lost -1 replaced? → stop",
          "P 5": "lost -1 replaced?",
          "P ad": "lost -1 replaced? → stop",
          "X 1": "lost -1 replaced? → stop",
          "X ad": "lost -1 replaced? → stop",
          "ad's id": "on 1 ad",
          "ad's id held": "on 2 ad",
          "ad's id, of A": "on 1 ad",
          "ad's id, of P": "lost -1 replaced? → stop",
          "nothing": "lost -1",
        },
        "asked": {
          "A -1": "on -1 stopped?",
          "A 0": "ended 0 → stop",
          "A 1": "on 1",
          "A 2": "on 2",
          "A 3": "on 3",
          "A 5": "on 5 stopped?",
          "A ad": "on 1 ad",
          "A ad cut": "on 3 ad",
          "A ad held": "on -1 ad stopped?",
          "A bad": "failed -1 → stop",
          "A cut": "on 3",
          "A refused": "on -1 refused?",
          "P 1": "lost -1 replaced? → stop",
          "P 5": "lost -1 replaced?",
          "P ad": "lost -1 replaced? → stop",
          "X 1": "asked -1 replaced?",
          "X ad": "asked -1",
          "ad's id": "on 1 ad",
          "ad's id held": "on -1 ad",
          "ad's id, of A": "on 1 ad",
          "ad's id, of P": "lost -1 replaced? → stop",
          "nothing": "asked -1 stopped?",
        },
        "asked to wait": {
          "A -1": "on -1",
          "A 0": "ended 0 → stop",
          "A 1": "on 1 → pause",
          "A 2": "on 2",
          "A 3": "on 3",
          "A 5": "on 5",
          "A ad": "on 1 ad",
          "A ad cut": "on 2 ad",
          "A ad held": "on 2 ad",
          "A bad": "failed -1 → stop",
          "A cut": "on 2",
          "A refused": "on -1 refused?",
          "P 1": "lost -1 replaced? → stop",
          "P 5": "lost -1 replaced?",
          "P ad": "lost -1 replaced? → stop",
          "X 1": "asked -1 replaced?",
          "X ad": "asked -1",
          "ad's id": "on 1 ad",
          "ad's id held": "on 2 ad",
          "ad's id, of A": "on 1 ad",
          "ad's id, of P": "lost -1 replaced? → stop",
          "nothing": "asked -1",
        },
        "asked, A again": {
          "A -1": "asked -1",
          "A 0": "asked -1",
          "A 1": "asked -1",
          "A 2": "asked -1",
          "A 3": "asked -1",
          "A 5": "asked -1",
          "A ad": "on 1 ad",
          "A ad cut": "on 3 ad",
          "A ad held": "on -1 ad stopped?",
          "A bad": "asked -1",
          "A cut": "asked -1",
          "A refused": "asked -1",
          "P 1": "lost -1 replaced? → stop",
          "P 5": "lost -1 replaced?",
          "P ad": "lost -1 replaced? → stop",
          "X 1": "lost -1 replaced? → stop",
          "X ad": "lost -1 replaced? → stop",
          "ad's id": "on 1 ad",
          "ad's id held": "on -1 ad",
          "ad's id, of A": "on 1 ad",
          "ad's id, of P": "lost -1 replaced? → stop",
          "nothing": "asked -1 stopped?",
        },
        "ended": {
          "A -1": "ended 0",
          "A 0": "ended 0",
          "A 1": "ended 0 → stop",
          "A 2": "ended 0",
          "A 3": "ended 0 → stop",
          "A 5": "ended 0",
          "A ad": "ended 0 ad",
          "A ad cut": "ended 0 ad",
          "A ad held": "ended 0 ad",
          "A bad": "ended 0",
          "A cut": "ended 0 → stop",
          "A refused": "ended 0",
          "P 1": "ended 0 → stop",
          "P 5": "ended 0",
          "P ad": "ended 0 → stop",
          "X 1": "ended 0 → stop",
          "X ad": "ended 0 → stop",
          "ad's id": "ended 0 ad",
          "ad's id held": "ended 0 ad",
          "ad's id, of A": "ended 0 ad",
          "ad's id, of P": "ended 0 → stop",
          "nothing": "ended 0",
        },
        "failed": {
          "A -1": "failed -1",
          "A 0": "failed -1",
          "A 1": "failed -1 → stop",
          "A 2": "failed -1",
          "A 3": "failed -1 → stop",
          "A 5": "failed -1",
          "A ad": "failed -1 ad",
          "A ad cut": "failed -1 ad",
          "A ad held": "failed -1 ad",
          "A bad": "failed -1",
          "A cut": "failed -1 → stop",
          "A refused": "failed -1",
          "P 1": "failed -1 → stop",
          "P 5": "failed -1",
          "P ad": "failed -1 → stop",
          "X 1": "failed -1 → stop",
          "X ad": "failed -1 → stop",
          "ad's id": "failed -1 ad",
          "ad's id held": "failed -1 ad",
          "ad's id, of A": "failed -1 ad",
          "ad's id, of P": "failed -1 → stop",
          "nothing": "failed -1",
        },
        "in an ad": {
          "A -1": "on -1 stopped?",
          "A 0": "ended 0 → stop",
          "A 1": "on 1",
          "A 2": "on 2",
          "A 3": "on 3",
          "A 5": "on 5 stopped?",
          "A ad": "on 1 ad",
          "A ad cut": "on 3 ad",
          "A ad held": "on -1 ad stopped?",
          "A bad": "failed -1 → stop",
          "A cut": "on 3",
          "A refused": "on -1 refused?",
          "P 1": "lost -1 replaced? → stop",
          "P 5": "lost -1 replaced?",
          "P ad": "lost -1 replaced? → stop",
          "X 1": "lost -1 replaced? → stop",
          "X ad": "lost -1 replaced? → stop",
          "ad's id": "on 1 ad",
          "ad's id held": "on -1 ad",
          "ad's id, of A": "on 1 ad",
          "ad's id, of P": "lost -1 replaced? → stop",
          "nothing": "lost -1 stopped?",
        },
        "lost": {
          "A -1": "on -1 stopped?",
          "A 0": "ended 0 → stop",
          "A 1": "on 1",
          "A 2": "on 2",
          "A 3": "on 3",
          "A 5": "on 5 stopped?",
          "A ad": "on 1 ad",
          "A ad cut": "on 3 ad",
          "A ad held": "on -1 ad stopped?",
          "A bad": "failed -1 → stop",
          "A cut": "on 3",
          "A refused": "on -1 refused?",
          "P 1": "lost -1 replaced? → stop",
          "P 5": "lost -1 replaced?",
          "P ad": "lost -1 replaced? → stop",
          "X 1": "lost -1 replaced? → stop",
          "X ad": "lost -1 replaced? → stop",
          "ad's id": "on 1 ad",
          "ad's id held": "on -1 ad",
          "ad's id, of A": "on 1 ad",
          "ad's id, of P": "lost -1 replaced? → stop",
          "nothing": "lost -1 stopped?",
        },
        "none": {
          "A -1": "none",
          "A 0": "none",
          "A 1": "none → stop",
          "A 2": "none",
          "A 3": "none → stop",
          "A 5": "none",
          "A ad": "none → stop",
          "A ad cut": "none → stop",
          "A ad held": "none",
          "A bad": "none",
          "A cut": "none → stop",
          "A refused": "none",
          "P 1": "none → stop",
          "P 5": "none",
          "P ad": "none → stop",
          "X 1": "none → stop",
          "X ad": "none → stop",
          "ad's id": "none → stop",
          "ad's id held": "none",
          "ad's id, of A": "none → stop",
          "ad's id, of P": "none → stop",
          "nothing": "none",
        },
        "paused": {
          "A -1": "on -1",
          "A 0": "ended 0 → stop",
          "A 1": "on 1",
          "A 2": "on 2",
          "A 3": "on 3",
          "A 5": "on 5",
          "A ad": "on 1 ad",
          "A ad cut": "on 2 ad",
          "A ad held": "on 2 ad",
          "A bad": "failed -1 → stop",
          "A cut": "on 2",
          "A refused": "on -1 refused?",
          "P 1": "lost -1 replaced? → stop",
          "P 5": "lost -1 replaced?",
          "P ad": "lost -1 replaced? → stop",
          "X 1": "lost -1 replaced? → stop",
          "X ad": "lost -1 replaced? → stop",
          "ad's id": "on 1 ad",
          "ad's id held": "on 2 ad",
          "ad's id, of A": "on 1 ad",
          "ad's id, of P": "lost -1 replaced? → stop",
          "nothing": "lost -1",
        },
        "playing": {
          "A -1": "on -1 stopped?",
          "A 0": "ended 0 → stop",
          "A 1": "on 1",
          "A 2": "on 2",
          "A 3": "on 3",
          "A 5": "on 5 stopped?",
          "A ad": "on 1 ad",
          "A ad cut": "on 3 ad",
          "A ad held": "on -1 ad stopped?",
          "A bad": "failed -1 → stop",
          "A cut": "on 3",
          "A refused": "on -1 refused?",
          "P 1": "lost -1 replaced? → stop",
          "P 5": "lost -1 replaced?",
          "P ad": "lost -1 replaced? → stop",
          "X 1": "lost -1 replaced? → stop",
          "X ad": "lost -1 replaced? → stop",
          "ad's id": "on 1 ad",
          "ad's id held": "on -1 ad",
          "ad's id, of A": "on 1 ad",
          "ad's id, of P": "lost -1 replaced? → stop",
          "nothing": "lost -1 stopped?",
        },
      }
    `);
  });
  test("the_same_reading_once_it_had_the_time_where_it_is_not_the_same", () => {
    const [soon, late] = [readings(100), readings(700)];
    const changed = Object.entries(late).map(([song, row]) => [song, Object.fromEntries(Object.entries(row).filter(([show, says]) => says !== soon[song][show]))] as const);
    expect(Object.fromEntries(changed.filter(([, row]) => Object.keys(row).length > 0))).toMatchInlineSnapshot(`
      {
        "asked": {
          "X 1": "lost -1 replaced? → stop",
          "X ad": "on 1 ad",
          "nothing": "lost -1 stopped?",
        },
        "asked to wait": {
          "X 1": "lost -1 replaced? → stop",
          "X ad": "on 1 ad",
          "nothing": "lost -1",
        },
        "asked, A again": {
          "A -1": "on -1 stopped?",
          "A 0": "ended 0 → stop",
          "A 1": "on 1",
          "A 2": "on 2",
          "A 3": "on 3",
          "A 5": "on 5 stopped?",
          "A bad": "failed -1 → stop",
          "A cut": "on 3",
          "A refused": "on -1 refused?",
          "nothing": "lost -1 stopped?",
        },
      }
    `);
  });
  test("what_the_player_says_on_the_way_of_a_load", () => {
    const says = (name: string, event: object, show: string) => [name, (song: string) => cell(song, event, SHOWS[show], 40)] as const;
    const columns = Object.fromEntries([
      says("2, still X", { state: PAUSED }, "X 1"),
      says("-1, still X", { state: UNSTARTED }, "X 1"),
      says("2 of A", { state: PAUSED }, "A 2"),
      says("-1 of A", { state: UNSTARTED }, "A -1"),
      says("0 of A", { state: ENDED }, "A 0"),
      says("an error of A", { error: true }, "A bad"),
      says("an error late, of X", { error: true }, "X 1"),
      says("3 of A", { state: BUFFERING }, "A 3"),
      says("5 of A", { state: CUED }, "A 5"),
    ]);
    const { asked, "asked, A again": again, "asked to wait": waits } = table(columns);
    expect({ asked, "asked, A again": again, "asked to wait": waits }).toMatchInlineSnapshot(`
      {
        "asked": {
          "-1 of A": "on -1 stopped?",
          "-1, still X": "asked -1 replaced?",
          "0 of A": "ended 0 → stop",
          "2 of A": "on 2",
          "2, still X": "asked -1 replaced?",
          "3 of A": "on 3",
          "5 of A": "on 5 stopped?",
          "an error late, of X": "asked -1 replaced?",
          "an error of A": "failed -1 → stop",
        },
        "asked to wait": {
          "-1 of A": "on -1",
          "-1, still X": "asked -1 replaced?",
          "0 of A": "ended 0 → stop",
          "2 of A": "on 2",
          "2, still X": "asked -1 replaced?",
          "3 of A": "on 3",
          "5 of A": "on 5",
          "an error late, of X": "asked -1 replaced?",
          "an error of A": "failed -1 → stop",
        },
        "asked, A again": {
          "-1 of A": "asked -1",
          "-1, still X": "lost -1 replaced? → stop",
          "0 of A": "asked -1",
          "2 of A": "asked -1",
          "2, still X": "lost -1 replaced? → stop",
          "3 of A": "on 3",
          "5 of A": "asked -1",
          "an error late, of X": "lost -1 replaced? → stop",
          "an error of A": "asked -1",
        },
      }
    `);
  });
  test("every_command", () => {
    const shown: Record<string, string> = { none: "P 5", asked: "X 1", "asked, A again": "A 1", "asked to wait": "X 1", playing: "A 1", paused: "A 2", "in an ad": "A ad", "ad paused": "A ad held", lost: "P 5", ended: "P 5", failed: "A bad" };
    expect(table(Object.fromEntries(Object.entries(COMMANDS).map(([name, event]) => [name, (song) => cell(song, event, SHOWS[shown[song]], 100)])))).toMatchInlineSnapshot(`
      {
        "ad paused": {
          "again": "on 2 ad",
          "pause": "on 2 ad → pause",
          "play": "on 2 ad → play",
          "renew": "asked -1 → cue at 4",
          "seek": "on 2 ad",
          "stop": "none → stop",
        },
        "asked": {
          "again": "asked -1 replaced?",
          "pause": "asked -1 → cue at 4",
          "play": "asked -1 → load at 4",
          "renew": "asked -1 replaced?",
          "seek": "asked -1 → load at 9",
          "stop": "none → stop",
        },
        "asked to wait": {
          "again": "asked -1 replaced?",
          "pause": "asked -1 → cue at 4",
          "play": "asked -1 → load at 4",
          "renew": "asked -1 replaced?",
          "seek": "asked -1 → cue at 9",
          "stop": "none → stop",
        },
        "asked, A again": {
          "again": "asked -1",
          "pause": "asked -1 → cue at 4",
          "play": "asked -1 → load at 4",
          "renew": "asked -1",
          "seek": "asked -1 → load at 9",
          "stop": "none → stop",
        },
        "ended": {
          "again": "ended 0",
          "pause": "ended 0",
          "play": "asked -1 → load at 0",
          "renew": "ended 0",
          "seek": "asked -1 → load at 9",
          "stop": "none → stop",
        },
        "failed": {
          "again": "failed -1",
          "pause": "failed -1",
          "play": "asked -1 → load at 4",
          "renew": "failed -1",
          "seek": "failed -1",
          "stop": "none → stop",
        },
        "in an ad": {
          "again": "on 1 ad",
          "pause": "on 1 ad → pause",
          "play": "on 1 ad → play",
          "renew": "asked -1 → load at 4",
          "seek": "on 1 ad",
          "stop": "none → stop",
        },
        "lost": {
          "again": "lost -1 replaced?",
          "pause": "asked -1 → cue at 7",
          "play": "asked -1 → load at 7",
          "renew": "lost -1 replaced?",
          "seek": "asked -1 → load at 9",
          "stop": "none → stop",
        },
        "none": {
          "again": "none",
          "pause": "none",
          "play": "none",
          "renew": "none",
          "seek": "none",
          "stop": "none",
        },
        "paused": {
          "again": "on 2",
          "pause": "on 2 → pause",
          "play": "on 2 → play",
          "renew": "asked -1 → cue at 7",
          "seek": "on 2 → seek",
          "stop": "none → stop",
        },
        "playing": {
          "again": "on 1",
          "pause": "on 1 → pause",
          "play": "on 1 → play",
          "renew": "asked -1 → load at 7",
          "seek": "on 1 → seek",
          "stop": "none → stop",
        },
      }
    `);
  });
});

describe("whatever comes, in any order", () => {
  /** The same numbers each time. */
  const random = (seed: number) => () => ((seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648) / 2_147_483_648);
  const pick = <T,>(next: () => number, all: T[]) => all[Math.floor(next() * all.length)];
  const EVENTS = [{}, {}, {}, { error: true }, ...[UNSTARTED, ENDED, PLAYING, PAUSED, BUFFERING, CUED].map((state) => ({ state }))];
  const ORDERS = [load(), load(false), load(true, "B"), ...Object.values(COMMANDS)];

  test("the_page_alone_only_ever_stops_what_is_not_the_songs_and_each_end_and_failure_counts_once", () => {
    for (let seed = 1; seed <= 400; seed += 1) {
      const next = random(seed);
      let state: State = { has: null, song: null };
      let at = 1_000_000;
      for (let turn = 0; turn < 60; turn += 1) {
        at += pick(next, [5, 40, 250, 250, 700]);
        const ordered = next() < 0.2;
        const event = ordered ? pick(next, ORDERS) : pick(next, EVENTS);
        const see = { ...pick(next, Object.values(SHOWS)), opening: next() < 0.1 };
        const was = state;
        const { asks, ...now } = step(state, event, see, at);
        state = now;
        // An ad that is not known to be the page's is never cut, but by a load or a stop.
        if (was.song && see.ad && !see.opening && [null, "A", "X"].includes(see.about) && (see.about === null || see.about === was.song.id)) {
          const cuts = asks.map(([name]) => name).filter((name) => name !== "pause" && name !== "play");
          const mayCut = "load" in event || "stop" in event || "again" in event || "renew" in event || ("play" in event && ["ended", "failed"].includes(was.song.phase)) || (ordered && was.song.phase === "asked");
          if (!mayCut) expect(cuts, `seed ${seed}, turn ${turn}: ${JSON.stringify([event, see, was.song])}`).toEqual([]);
        }
        const { song, again, gaveUp } = tell(now.song, at);
        const why = `seed ${seed}, turn ${turn}: ${JSON.stringify([event, see, was.song, now.song])}`;
        if (!ordered) {
          // The song's own sound, or its ad's, is never stopped; only a pause it did not heed is said again.
          const says = now.song?.phase === "on" ? "pause" : "stop";
          expect(asks.every(([name]) => name === says), why).toBe(true);
          if (says === "pause" && asks.length > 0) expect([now.song.play, see.ad, see.state === PLAYING], why).toEqual([false, null, true]);
        }
        if (was.song && now.song && !ordered) {
          const { ends, failures } = was.song;
          expect(now.song.ends - ends, why).toBe(was.song.phase !== "ended" && now.song.phase === "ended" ? 1 : 0);
          expect(now.song.failures - failures, why).toBe(was.song.phase !== "failed" && now.song.phase === "failed" ? 1 : 0);
        }
        expect(again === null || gaveUp === null, why).toBe(true);
        if (song) expect([song.state === ENDED, song.status !== null, song.frame && song.state === UNSTARTED && !song.ad && now.song.phase !== "on"], why).toEqual([now.song.phase === "ended", now.song.phase === "failed", false]);
      }
    }
  });
});

describe("one after the other", () => {
  type Step = [event: object, see: See, ms: number];
  const run = (...steps: Step[]) => {
    let [state, at]: [State, number] = [{ has: null, song: null }, 1_000_000];
    const asks: string[] = [];
    const told = steps.map(([event, see, ms]) => {
      const { asks: more, ...next } = step(state, event, see, (at += ms));
      state = next;
      asks.push(...more.map(([name]) => name));
      return tell(state.song, at);
    });
    return { told, last: told.at(-1)!, asks, song: state.song };
  };
  const start: Step[] = [[load(true, "A", 0), of("X", PLAYING), 0], [{ state: BUFFERING }, of("A", BUFFERING, { timeS: 0 }), 60], [{ state: PLAYING }, of("A", PLAYING, { timeS: 0.1 }), 500]];

  test("the_same_song_again_is_not_its_run_before", () => {
    // As measured: 2 at 21 ms, -1 at 45, 3 at 140, 1 at 548.
    const { told } = run(...start, [load(true, "A", 3), of("A", PLAYING, { timeS: 15 }), 5_000], [{ state: PAUSED }, of("A", PAUSED, { timeS: 15 }), 21], [{ state: UNSTARTED }, of("A", UNSTARTED, { timeS: 15 }), 24], [{ error: true }, of("A", UNSTARTED, { timeS: 15, status: "ERROR" }), 5], [{ state: BUFFERING }, of("A", BUFFERING, { timeS: 0 }), 90], [{ state: PLAYING }, of("A", PLAYING, { timeS: 3 }), 408]);
    expect(told.slice(3).map(({ song }) => [song.state, song.timeS, song.failures])).toEqual([[UNSTARTED, 3, 0], [UNSTARTED, 3, 0], [UNSTARTED, 3, 0], [UNSTARTED, 3, 0], [BUFFERING, 3, 0], [PLAYING, 3, 0]]);
  });

  test("a_play_or_a_pause_is_not_undone_by_what_the_player_still_says", () => {
    const paused: Step[] = [[{ pause: {} }, of("A", PLAYING), 1_000], [{}, of("A", PLAYING), 100], [{}, of("A", PAUSED), 100], [{}, of("A", PAUSED), 5_000]];
    expect(run(...start, ...paused.slice(0, 2)).song.play).toBe(false);
    // Paused for long, played, and read once more before the player goes on.
    const played = run(...start, ...paused, [{ play: {} }, of("A", PAUSED), 0], [{}, of("A", PAUSED), 100], [{}, of("P", CUED), 100]);
    expect(played.song.play).toBe(true);
    expect(run(...start, [{}, of("A", PAUSED), 1_000], [{}, of("A", PAUSED), 700]).song.play).toBe(false);
  });

  test("an_order_the_player_is_slow_to_follow_holds", () => {
    // It had done as told before, so what it still does could be the person's.
    const slow = (state: number): Step[] => Array.from({ length: 8 }, () => [{}, of("A", state), 250]);
    const paused = run(...start, [{ pause: {} }, of("A", PLAYING), 1_000], ...slow(PLAYING));
    expect([paused.song.play, new Set(paused.asks.slice(1))]).toEqual([false, new Set(["pause"])]);
    expect(run(...start, [{ pause: {} }, of("A", PLAYING), 1_000], [{}, of("A", PAUSED), 250], [{ play: {} }, of("A", PAUSED), 1_000], ...slow(PAUSED)).song.play).toBe(true);
  });
  test("a_song_that_waits_is_played_by_the_person_but_not_by_a_new_try", () => {
    const waits: Step[] = [[load(false), of("X", PLAYING), 0], [{ state: CUED }, of("A", CUED), 250]];
    const plays: Step[] = [[{}, of("A", PLAYING), 250], [{}, of("A", PLAYING), 700]];
    const played = run(...waits, ...plays);
    expect([played.song.play, played.asks]).toEqual([true, ["load"]]);
    const again = run(...waits, [{}, of("P", CUED), 1_000], [{}, of("P", CUED), 250], [{ again: { loadId: 1 } }, of("P", CUED), 0], ...plays);
    expect([again.song.play, again.asks]).toEqual([false, ["load", "load", "pause", "pause"]]);
  });
  // The player's own seek plays a song that only waits. It is put to wait at the new place, and there it is played from.
  test("a_seek_in_a_song_that_waits_does_not_play_it", () => {
    const waits: Step[] = [[load(false), of("X", PLAYING), 0], [{ state: CUED }, of("A", CUED), 250]];
    for (const state of [CUED, UNSTARTED]) {
      const sought = run(...waits, [{ seek: { atS: 9 } }, of("A", state), 1_000]);
      expect([sought.asks, sought.song.play, sought.last.song.timeS]).toEqual([["load", "load"], false, 9]);
    }
    const there = run(...waits, [{ seek: { atS: 9 } }, of("A", CUED), 1_000], [{ state: CUED }, of("A", CUED), 250], [{ play: {} }, of("A", CUED), 1_000]);
    expect([there.song.play, there.song.atS, there.asks.at(-1)]).toEqual([true, 9, "play"]);
  });
  test("an_ad_by_the_songs_id_is_the_songs_with_no_answer_yet", () => {
    const { asks, last } = run(...start, [{}, { ...ad({}, "A", null), opening: true }, 1_000]);
    expect([asks, last.song.ad]).toEqual([["load"], true]);
  });

  test("where_it_is_is_told_by_a_song_that_goes_or_by_its_own_ad", () => {
    const was = { timeS: 15 };
    for (const state of [BUFFERING, UNSTARTED, CUED]) expect(run(...start, [load(true, "A", 3), of("A", PLAYING, was), 5_000], [{ state: BUFFERING }, of("A", BUFFERING, was), 100], [{}, of("A", state, was), 100]).last.song.timeS).toBe(3);
    expect(run(...start, [{}, { ...ad({}), timeS: 20 }, 1_000]).last.song.timeS).toBe(20);
    for (const state of [UNSTARTED, PLAYING]) expect(run(...start, [{}, { ...ad({}, "ad-1"), state, timeS: 20 }, 1_000]).last.song.timeS).toBe(0.1);
    // Before the song it reads 0, wherever the song is to start.
    expect(run([load(true, "A", 6), of("X", PLAYING), 0], [{}, ad({}), 500]).last.song.timeS).toBe(6);
  });
  test("to_the_very_start_while_paused", () => {
    const { told } = run(...start, [{ pause: {} }, of("A", PLAYING, { timeS: 10 }), 9_000], [{ seek: { atS: 0 } }, of("A", PAUSED, { timeS: 10 }), 500], [{}, of("A", PAUSED, { timeS: 10 }), 50], [{}, of("A", PAUSED, { timeS: 0 }), 250]);
    expect(told.slice(-3).map(({ song }) => song.timeS)).toEqual([0, 10, 0]);
  });

  /** An ad that comes with `about`: unless told, nothing says of what it is but the id of a song. */
  const ad = (more: object, id = "A", about: string | null = id.startsWith("ad") ? null : id) => of(id, UNSTARTED, { timeS: 0, about, ad: { ...AD, ...more } });
  test.each([["A", "A", "stopped"], ["ad-1", "A", "stopped"], ["ad-1", null, null]])("each_of_two_ads_starts_by_itself (the player says %s, of %p)", (id, about, again) => {
    const second = id === "A" ? "A" : "ad-2";
    const held = { playing: false, timeS: 0 };
    const { last, song, asks } = run(start[0], start[1], [{}, ad({ timeS: 3 }, id, about), 500], [{}, ad(held, second, about), 3_000], [{}, ad(held, second, about), 250], [{}, ad(held, second, about), 250]);
    // One that may not be the song's is not asked for again: that would cut it.
    expect([last.again, last.song.state, last.song.ad, song.play, asks]).toEqual([again, UNSTARTED, true, true, ["load"]]);
  });
  test("an_ad_whose_video_is_not_there_yet_never_played", () => {
    const { told, last } = run(start[0], start[1], [{}, ad({ playing: false, ready: false }), 500], [{}, ad({ playing: false, timeS: 0 }), 100], [{}, ad({ playing: false, timeS: 0 }), 250]);
    expect(told.slice(2).map(({ song }) => song.state)).toEqual([UNSTARTED, UNSTARTED, UNSTARTED]);
    expect(last.again).toBe("stopped");
  });
  test("an_ad_of_the_song_before_is_not_the_next_ones", () => {
    for (const id of ["X", "ad-1"]) {
      const { told, song } = run([{}, of("X", BUFFERING), 0], [load(true, "A", 0), ad({}, id), 1_000], [{}, ad({}, id), 40], [{ state: BUFFERING }, of("A", BUFFERING), 20], [{}, ad({ playing: false }), 500]);
      expect(told.slice(1).map((t) => t.song.ad)).toEqual([false, false, false, true]);
      expect(song.ad.played).toBe(false);
    }
  });
  test.each(["P", "ad-1"])("an_ad_of_a_list_being_opened_stops_with_it (the player says %s)", (id) => {
    const { asks, last } = run(...start, [{}, { ...ad({}, id), opening: true }, 1_000]);
    expect([asks, last.song.ad, last.again]).toEqual([["load", "stop"], false, null]);
  });
  test.each(["A", "ad-1"])("the_songs_own_ad_is_left_alone_while_a_list_opens (the player says %s)", (id) => {
    const { asks, last } = run(...start, [{}, ad({}, id), 1_000], [{}, { ...ad({ timeS: 1.2 }, id), opening: true }, 250], [{}, { ...ad({ playing: false, timeS: 1.3 }, id), opening: true }, 250]);
    expect([asks, last.song.ad, last.song.state]).toEqual([["load"], true, PAUSED]);
  });
  test("the_ad_of_a_list_stops_after_one_of_the_songs_own_too", () => {
    expect(run(...start, [{}, ad({}, "ad-1"), 1_000], [{}, { ...ad({}, "ad-2"), opening: true }, 1_000]).asks).toEqual(["load", "stop"]);
    expect(run(...start, [{}, ad({}, "ad-1"), 1_000], [{}, { ...ad({}, "ad-2", "P"), opening: true }, 1_000]).asks).toEqual(["load", "stop"]);
  });
  test("the_second_ad_of_the_song_is_its_own_while_a_list_opens", () => {
    const { asks, last } = run(...start, [{}, ad({}, "ad-1", "A"), 1_000], [{}, { ...ad({ timeS: 0 }, "ad-2", "A"), opening: true }, 1_000]);
    expect([asks, last.song.ad]).toEqual([["load"], true]);
  });

  /** What was there when the song was asked for: another one, nothing, itself, an ad of another one. */
  const OVER: Record<string, Step[]> = {
    "another song": [[{}, of("X", PLAYING), 0]],
    nothing: [[{}, NOTHING, 0]],
    itself: [[load(true, "A", 0), NOTHING, 0], [{}, of("A", PLAYING), 700]],
    "its own ad": [[load(true, "A", 0), NOTHING, 0], [{}, ad({ timeS: 8 }), 700]],
    "another's ad": [[load(true, "X", 0), NOTHING, 0], [{}, ad({ timeS: 8 }, "ad-0", "X"), 500]],
  };
  describe.each(Object.keys(OVER))("an ad that comes before any word of its song, over %s", (over) => {
    const asked: Step[] = [...OVER[over], [load(true, "A", 0), OVER[over].at(-1)![1], 100]];
    test.each([["A", "A"], ["ad-1", "A"], ["ad-1", null]])("the_player_says_%s_of_%p", (id, about) => {
      const cuts = (steps: Step[]) => run(...steps).asks.slice(run(...asked).asks.length);
      const comes: Step[] = [[{}, ad({ timeS: 0 }, id, about), 50], [{}, ad({ timeS: 0.6 }, id, about), 600]];
      expect(cuts([...asked, ...comes])).toEqual([]);
      expect(run(...asked, ...comes).told.slice(-2).map((t) => [t.song.ad, t.song.state, t.again])).toEqual([[true, PLAYING, null], [true, PLAYING, null]]);
      // Paused at once: the ad is, and the song does not start by itself after it.
      const paused = ad({ playing: false, timeS: 0 }, id, about);
      const after: Step[] = [...asked, comes[0], [{ pause: {} }, comes[0][1], 10], [{}, paused, 250], [{}, paused, 5_000], [{ state: BUFFERING }, of("A", BUFFERING, { timeS: 0 }), 100], [{ state: PLAYING }, of("A", PLAYING, { timeS: 0.1 }), 300], [{ state: PAUSED }, of("A", PAUSED, { timeS: 0.1 }), 20], [{}, of("A", PAUSED, { timeS: 0.1 }), 5_000]];
      expect([cuts(after), run(...after).song.play, run(...after).last.again]).toEqual([["pause", "pause"], false, null]);
    });
  });
  // Asked for twice in a moment, the ad of now may look like the one before going on.
  test.each([["A", "A"], ["ad-1", "A"], ["A", null], ["ad-1", null]])("no_order_cuts_an_ad_that_may_be_of_the_load_before (the player says %s, of %p)", (id, about) => {
    const twice: Step[] = [[load(true, "A", 0), of("X", PLAYING), 0], [{}, ad({ timeS: 0.05 }, id, about), 300], [load(true, "A", 0), ad({ timeS: 0.1 }, id, about), 50]];
    const now = ad({ timeS: 0.3 }, id, about);
    for (const [order, asks] of [[{ pause: {} }, ["pause"]], [{ play: {} }, ["play"]], [{ seek: { atS: 9 } }, []]] as [object, string[]][]) {
      const done = run(...twice, [{}, now, 400], [order, now, 10]);
      expect([done.asks, done.song.play, done.song.atS]).toEqual([["load", "load", ...asks], !("pause" in order), 0]);
    }
    // Paused, the song does not start by itself after it.
    const then = run(...twice, [{ pause: {} }, now, 400], [{}, ad({ playing: false, timeS: 0.3 }, id, about), 5_000], [{ state: BUFFERING }, of("A", BUFFERING, { timeS: 0 }), 100], [{ state: PLAYING }, of("A", PLAYING, { timeS: 0.1 }), 300]);
    expect([then.asks, then.song.play]).toEqual([["load", "load", "pause", "pause"], false]);
  });
  test("an_order_over_an_ad_of_another_song_asks_for_its_own", () => {
    const over = OVER["another's ad"];
    expect(run(...over, [load(true, "A", 0), over[1][1], 100], [{ pause: {} }, ad({ timeS: 8.2 }, "ad-0", "X"), 100]).asks).toEqual(["load", "load", "load"]);
  });
  test("a_pause_the_ad_does_not_heed_holds_for_the_song", () => {
    const { asks, song } = run(start[0], start[1], [{}, ad({}), 500], [{ pause: {} }, ad({ timeS: 1.1 }), 100], [{}, ad({ timeS: 3 }), 2_000], [{}, of("A", PLAYING, { timeS: 0.1 }), 2_000]);
    expect([asks, song.play]).toEqual([["load", "pause", "pause"], false]);
  });
  test("an_ad_played_on_in_the_player_brings_its_song", () => {
    const paused = ad({ playing: false, timeS: 2 });
    const { asks, song } = run(start[0], start[1], [{}, ad({}), 500], [{ pause: {} }, ad({}), 100], [{}, paused, 100], [{}, ad({ timeS: 3 }), 2_000], [{}, ad({ timeS: 4 }), 1_000], [{}, of("A", PLAYING, { timeS: 0.1 }), 2_000]);
    expect([asks, song.play]).toEqual([["load", "pause"], true]);
  });
  test("an_ad_of_a_song_the_page_starts_stops_with_it_list_or_not", () => {
    for (const id of ["P", "ad-1"]) {
      const { asks, last } = run(...start, [{}, ad({}, id, "P"), 1_000], [{ pause: {} }, { ...ad({}, id, "P"), ad: { playing: false, ready: true, timeS: 1 } }, 100]);
      expect([asks, last.song.ad, last.song.state]).toEqual([["load", "stop", "load"], false, UNSTARTED]);
    }
  });
  test.each(["X", "ad-1"])("an_ad_of_the_song_before_is_the_pages_once_the_song_was_there (the player says %s)", (id) => {
    const playing = ad({ timeS: 0.1 }, id, "X");
    // The page's own queue goes back to it after the end, or while the song plays; or a list opens with it.
    expect(run(...start, [{}, of("A", ENDED), 20_000], [{}, playing, 1_200]).asks).toEqual(["load", "stop", "stop"]);
    for (const opening of [false, true]) expect(run(...start, [{}, { ...playing, opening }, 5_000]).asks).toEqual(["load", "stop"]);
    // An ad of the song itself is word enough of it.
    expect(run(start[0], [{}, ad({}), 300], [{}, playing, 5_000]).asks).toEqual(["load", "stop"]);
    // Until then it may be what the player had, list or not; so it may after one that says nothing of whose it is.
    for (const opening of [false, true]) {
      expect(run(start[0], [{}, { ...playing, opening }, 100], [{}, { ...playing, opening }, 1_000]).asks).toEqual(["load"]);
      expect(run(start[0], [{}, ad({}, "ad-0"), 300], [{}, { ...playing, opening }, 1_000]).asks).toEqual(["load"]);
    }
  });
  test("a_paused_song_that_a_list_starts_is_not_played_by_the_person", () => {
    const paused: Step[] = [...start, [{ pause: {} }, of("A", PLAYING), 1_000], [{}, of("A", PAUSED), 250]];
    const opened = (state: number, opening: boolean, ms: number): Step => [{}, of("A", state, { opening }), ms];
    const { asks, song } = run(...paused, opened(PAUSED, true, 250), opened(BUFFERING, true, 250), opened(PLAYING, false, 600), opened(PLAYING, false, 250), opened(PAUSED, false, 1_000));
    expect([asks, song.play]).toEqual([["load", "pause", "pause", "pause"], false]);
    // One that plays may still be paused by the person meanwhile.
    expect(run(...start, opened(PAUSED, true, 250), opened(PAUSED, true, 700)).song.play).toBe(false);
  });
  test("an_ad_of_the_song_before_that_stays_is_let_be", () => {
    const { asks, last } = run(...OVER["another's ad"], [load(true, "A", 0), OVER["another's ad"][1][1], 100], [{}, ad({ timeS: 9 }, "ad-0", "X"), 500], [{}, ad({ timeS: 10 }, "ad-0", "X"), 1_000]);
    expect([asks, last.song.ad, last.again, last.song.timeS]).toEqual([["load", "load"], true, null, 0]);
  });
  test("one_after_the_end_is_the_songs_and_plays_on", () => {
    const { asks, last } = run(...start, [{}, of("A", ENDED), 1_000], [{}, ad({}), 100], [{ pause: {} }, ad({ timeS: 1.5 }), 500], [{}, ad({ playing: false, timeS: 1.5 }), 5_000]);
    expect([asks, last.song.ad, last.song.state, last.song.ends]).toEqual([["load", "stop", "pause"], true, ENDED, 1]);
    expect(run(...start, [{}, of("A", ENDED), 1_000], [{}, ad({}, "P"), 100]).asks).toEqual(["load", "stop", "stop"]);
  });

  test("an_ad_is_cut_by_no_state_and_no_error_of_the_players", () => {
    const wrong = { state: ENDED, code: "auth", status: "ERROR" };
    const { asks, last } = run(...start, [{ error: true }, { ...ad({}), ...wrong, state: UNSTARTED }, 1_000], [{}, { ...ad({}), ...wrong }, 900], [{}, { ...ad({}), ...wrong }, 900]);
    expect([asks, last.again, last.song.ends, last.song.failures]).toEqual([["load"], null, 0, 0]);
    // The error was the ad's: the song goes through unstarted on its way, and is asked for again as one that stopped.
    const then = run(...start, [{ error: true }, ad({}), 1_000], [{}, of("A", UNSTARTED), 700], [{}, of("A", UNSTARTED), 250]);
    expect(then.last.again).toBe("stopped");
  });
  test("an_ad_that_ended_is_not_a_pause", () => {
    // Its media is paused and has nothing more, until the next one or the song.
    const { told, song } = run(start[0], start[1], [{}, ad({ timeS: 5 }), 500], [{}, ad({ playing: false, ready: false, timeS: 6 }), 250], [{}, ad({ playing: false, ready: false, timeS: 6 }), 700]);
    expect([told.slice(2).map((t) => t.song.state), song.play]).toEqual([[PLAYING, UNSTARTED, UNSTARTED], true]);
  });
  test("an_ad_is_another_by_its_id_too", () => {
    const { last } = run(start[0], start[1], [{}, ad({ timeS: 0.1 }, "ad-1"), 500], [{}, ad({ playing: false, timeS: 0.3 }, "ad-2"), 250]);
    expect(last.song.state).toBe(UNSTARTED);
  });

  test("an_order_counts_from_when_it_is_given", () => {
    const [played, paused] = [of("A", PLAYING), of("A", PAUSED)];
    // Paused or played in the player itself a moment before Linea says otherwise, and read once more as it was.
    expect(run(...start, [{}, paused, 1_000], [{ play: {} }, paused, 500], [{}, paused, 200]).song.play).toBe(true);
    expect(run([load(false), of("X", CUED), 0], [{}, played, 1_000], [{ pause: {} }, played, 500], [{}, played, 200]).song.play).toBe(false);
    // Nor does it count while the song is away.
    expect(run(...start, [{}, paused, 1_000], [{}, of("P", CUED), 300], [{}, paused, 400]).song.play).toBe(true);
  });
  test("asked_to_wait_over_itself_it_is_there_when_the_player_says_so", () => {
    expect(run(...start, [load(false), of("A", PLAYING), 5_000], [{ state: CUED }, of("A", CUED), 100]).last.song.state).toBe(CUED);
  });
  test("what_is_known_of_a_song_stays_known", () => {
    const { last } = run(...start, [{}, of("A", BUFFERING, { durationS: 0, about: null, clip: null }), 250], [{}, of("A", BUFFERING, { about: "X", clip: false }), 250]);
    expect(last.song).toMatchObject({ durationS: 20, clip: true });
  });
  test("whatever_is_ordered_the_page_is_silent_after_the_end", () => {
    expect(run(...start, [{}, of("A", ENDED), 1_000], [{ pause: {} }, of("P", PLAYING), 700]).asks).toEqual(["load", "stop", "stop"]);
  });

  const stuck = of("A", UNSTARTED);
  test("only_music_that_goes_on_starts_the_count_again", () => {
    const tried: Step[] = [[load(), of("X", PLAYING), 0], [{}, stuck, 700], [{}, stuck, 300], [{ again: { loadId: 1 } }, stuck, 0], [{ state: PLAYING }, of("A", PLAYING, { timeS: 4 }), 700]];
    expect(run(...tried).song.tries).toBe(1);
    expect(run(...tried, [{}, of("A", PLAYING, { timeS: 4.2 }), 250]).song.tries).toBe(0);
  });
  test("again_is_of_the_load_it_names", () => {
    const due: Step[] = [[load(), of("X", PLAYING), 0], [{}, stuck, 700], [{}, stuck, 300]];
    expect(run(...due, [{ again: { loadId: 9 } }, stuck, 0]).asks).toEqual(["load"]);
    expect(run(...due, [{ again: { loadId: 1 } }, stuck, 0]).asks).toEqual(["load", "load"]);
  });
  test("an_error_is_of_the_try_it_came_in", () => {
    const bare = of("A", UNSTARTED, { status: null });
    const first: Step[] = [[load(), of("X", PLAYING), 0], [{ error: true }, bare, 200], [{}, bare, 700]];
    expect(run(...first).last.again).toBe("refused");
    expect(run(...first, [{ again: { loadId: 1 } }, bare, 0], [{ state: BUFFERING }, of("A", BUFFERING), 100], [{}, stuck, 1_100], [{}, stuck, 250]).last.again).toBe("stopped");
  });

  test("cut_from_the_computers_sound_it_is_to_come_and_goes_on_from_where_it_was", () => {
    // The player still says that it plays, or waits, at 0 (measured: the error is of the media alone).
    const cut = (state: number) => of("A", state, { cut: true, timeS: 0 });
    const plays: Step[] = [...start, [{}, of("A", PLAYING), 250]];
    const played = run(...plays, [{}, cut(PLAYING), 250], [{}, cut(PLAYING), 5_000]);
    expect(played.last).toMatchObject({ again: null, song: { state: BUFFERING, timeS: 7 } });
    const paused = run(...plays, [{ pause: {} }, of("A", PAUSED), 100], [{}, cut(PAUSED), 700], [{}, cut(PAUSED), 5_000]);
    expect(paused.last).toMatchObject({ again: null, song: { state: PAUSED, timeS: 7 } });
    for (const [{ song }, play] of [[played, true], [paused, false]] as const) {
      expect(step({ has: "A", song }, { renew: {} }, cut(PLAYING), 2_000_000).asks).toEqual([["load", { id: "A", play, atS: 7 }]]);
    }
  });

  test("an_error_before_what_it_is", () => {
    const bare = of("A", UNSTARTED, { status: null });
    const said = run(start[0], [{ error: true }, bare, 200], [{}, bare, 250], [{}, of("A", UNSTARTED, { code: "auth", status: "ERROR" }), 250]);
    expect(said.told.map((t) => [t.song.failures, t.again])).toEqual([[0, null], [0, null], [0, null], [1, null]]);
    // The error of a song asked to wait counts too, with no code at all.
    expect(run([load(false), of("X", PLAYING), 0], [{ error: true }, of("A", UNSTARTED, { status: "ERROR" }), 200]).last.song.failures).toBe(1);
  });
  test("a_late_error_says_nothing_of_a_song_that_plays", () => {
    const late: Step[] = [...start, [{ error: true }, of("A", BUFFERING, { status: "OK" }), 100], [{}, of("A", BUFFERING, { status: "OK" }), 900]];
    expect(run(...late).last).toMatchObject({ again: null, gaveUp: null, song: { failures: 0 } });
    // Nor of what it does after it played, or was paused.
    for (const goes of [of("A", PLAYING), of("A", PAUSED)]) expect(run(...late, [{}, goes, 250], [{}, of("A", UNSTARTED), 700], [{}, of("A", UNSTARTED), 250]).last.again).toBe("stopped");
  });

  test("the_first_new_frame", () => {
    const frames = (n: number | null, more = {}) => of("A", PLAYING, { frames: n, ...more });
    const seen = (...all: See[]) => run([load(), of("X", PLAYING), 0], ...all.map((see) => [{}, see, 250] as Step)).last.song.frame;
    expect([seen(frames(500)), seen(frames(500), frames(500)), seen(frames(500), frames(501)), seen(frames(500), frames(0)), seen(frames(500), frames(0), frames(1)), seen(frames(null), frames(null))]).toEqual([false, false, true, false, true, false]);
    expect(seen(frames(1), frames(2, { ad: AD }))).toBe(false);
    // Seen no more once the page has another one there.
    expect(seen(frames(1), frames(2), of("P", CUED))).toBe(false);
  });
});
