import { describe, expect, test } from "bun:test";
import { SEEN, inksOf, leapersOf, leapsOf, met } from "./crossing";
import { META_LINE } from "./look";
import { FLIGHT_S, type Flight, type Measures, away, during, speeds } from "./morph";
import { type Asked, type PlayingSurface, barLineAlpha, barSeen, captionFit, captionSeen, linesByClip, listAside, listSeen, meltOf, placesOf, shadesOf } from "./places";

/** Each form as small as it goes, at its own size and big. */
const SIZES: Record<PlayingSurface, [number, number][]> = {
  column: [[360, 480], [600, 600], [900, 700]],
  wide: [[820, 560], [1100, 700]],
  immersive: [[640, 360], [800, 450], [1200, 675]],
  clipColumn: [[480, 640], [600, 716], [760, 900]],
  youtube: [[480, 423], [620, 640], [960, 530]],
  bar: [[420, 54], [600, 70], [900, 90]],
  home: [[360, 480], [712, 470], [1280, 800]],
};
const FORMS = Object.keys(SIZES) as PlayingSurface[];
const ALL = FORMS.flatMap((surface) => SIZES[surface].map((size) => ({ surface, size })));
const placed = ({ surface, size: [width, height] }: (typeof ALL)[number], more: Partial<Asked> = {}): Measures =>
  placesOf({ surface, width, height, hasTrack: true, hasDetail: true, alert: false, band: true, line: true, next: true, panel: false, ad: false, adRoom: null, ratio: 16 / 9, volume: true, rate: true, queue: true, homeSong: true, ...more }).at;
const flown = (from: Measures, to: Measures, speed: Measures = {}): Flight => {
  const flight = { from, speed, startedAtMs: 0 };
  return { ...flight, leaps: leapsOf(flight, to) };
};
/** What is one over another in some frame of the way, once each. */
function over(flight: Flight, to: Measures, untilMs = FLIGHT_S * 1000): string[] {
  const seen = new Set<string>();
  for (let ms = 0; ms <= untilMs; ms += 1000 / 60) for (const [a, b] of met(during(flight, to, ms))) seen.add(`${a.name} over ${b.name}`);
  return [...seen];
}

describe("no piece goes over another between two forms", () => {
  const WAYS = ALL.flatMap((from) => ALL.filter((to) => to.surface !== from.surface).map((to) => ({ from, to, name: `${from.surface} ${from.size} to ${to.surface} ${to.size}` })));
  /** With and without a volume and a rating; and the bar with the title in the line's place. */
  const EACH: Partial<Asked>[] = [{}, { volume: false }, { rate: false }, { volume: false, rate: false }, { line: false }];

  test("at_rest_every_piece_has_its_own_place", () => {
    for (const form of ALL) for (const more of EACH) expect(met(placed(form, more))).toEqual([]);
  });

  test("in_no_frame_of_any_way_there_or_back", () => {
    const crossed: string[] = [];
    for (const { from, to, name } of WAYS)
      for (const more of EACH) {
        const there = placed(to, more);
        for (const pair of over(flown(placed(from, more), there), there)) crossed.push(`${name}: ${pair}`);
      }
    expect(crossed).toEqual([]);
  });

  test("and_who_leaps_is_never_past_the_windows_right_side", () => {
    const out: string[] = [];
    for (const { from, to, name } of WAYS) {
      const there = placed(to);
      const flight = flown(placed(from), there);
      const leapers = leapersOf(flight, there);
      for (let ms = 0; ms <= FLIGHT_S * 1000; ms += 1000 / 60) {
        const at = during(flight, there, ms);
        for (const ink of inksOf(at)) if (leapers.some((piece) => piece === ink.piece) && ink.x + ink.width > at.w + 1) out.push(`${name}: ${ink.name} at ${ms.toFixed(0)} ms`);
      }
    }
    expect(out).toEqual([]);
  });

  test("nor_when_the_way_is_left_for_another_at_any_moment_of_it", () => {
    const crossed: string[] = [];
    const own = (surface: PlayingSurface) => placed({ surface, size: SIZES[surface][1] });
    for (const a of FORMS)
      for (const b of FORMS)
        for (const c of FORMS)
          for (const turn of [40, 120, 260, 480, 620]) {
            if (a === b || b === c) continue;
            const first = flown(own(a), own(b));
            const from = during(first, own(b), turn);
            for (const pair of over(flown(from, own(c), speeds(first, own(b), turn)), own(c))) crossed.push(`${a}, ${b} for ${turn} ms, ${c}: ${pair}`);
          }
    expect(crossed).toEqual([]);
  });

  /** How far, in px, the cover goes under what is beside it: the title and the artist, at Home, and the line, in the bar. */
  const under = (at: Measures, x: number, y: number, height: number) => Math.min(at.coverX + at.coverW - x, at.coverY + at.coverH - y, y + height - at.coverY);

  test("the_songs_title_and_artist_at_home_are_never_over_the_cover", () => {
    const over: string[] = [];
    let seen = 0;
    for (const { from, to, name } of WAYS) {
      if (from.surface !== "home" && to.surface !== "home") continue;
      const there = placed(to);
      const flight = flown(placed(from), there);
      for (let ms = 0; ms <= FLIGHT_S * 1000; ms += 1000 / 60) {
        // Home's own half of the way: in the other the text is the other form's, and one column has it over the cover.
        if (away(flight, ms) < 0.5 !== (to.surface === "home")) continue;
        const at = during(flight, there, ms);
        for (const text of ["title", "artist"]) {
          if (at[text] <= SEEN) continue;
          seen += 1;
          const deep = under(at, at[`${text}X`], at[`${text}Y`], at[`${text}Px`] * META_LINE);
          if (deep > 0) over.push(`${name}: ${text} by ${deep.toFixed(1)} px at ${ms.toFixed(0)} ms`);
        }
      }
    }
    expect(over).toEqual([]);
    expect(seen).toBeGreaterThan(100);
  });

  test("the_line_is_beside_the_cover_while_the_window_is_about_as_low_as_the_bar", () => {
    const over: string[] = [];
    let seen = 0;
    for (const { from, to, name } of WAYS) {
      if (from.surface !== "bar" && to.surface !== "bar") continue;
      const there = placed(to);
      const flight = flown(placed(from), there);
      const low = 1.5 * (from.surface === "bar" ? from : to).size[1];
      for (let ms = 0; ms <= FLIGHT_S * 1000; ms += 1000 / 60) {
        const at = during(flight, there, ms);
        if (at.h > low) continue;
        seen += 1;
        const deep = at.coverX + at.coverW - at.textX;
        if (deep > 0) over.push(`${name}: by ${deep.toFixed(1)} px at ${ms.toFixed(0)} ms`);
      }
    }
    expect(over).toEqual([]);
    expect(seen).toBeGreaterThan(100);
  });

  test("and_the_cover_stays_in_the_window", () => {
    const out: string[] = [];
    for (const { from, to, name } of WAYS) {
      const there = placed(to);
      const flight = flown(placed(from), there);
      for (let ms = 0; ms <= FLIGHT_S * 1000; ms += 1000 / 60) {
        const at = during(flight, there, ms);
        if (at.coverX < -1 || at.coverX + at.coverW > at.w + 1 || at.coverY + at.coverH > at.h + 1) out.push(`${name} at ${ms.toFixed(0)} ms`);
      }
    }
    expect(out).toEqual([]);
  });

  test("the_clips_shades_go_with_it_and_its_lines_are_gone_while_it_is_small", () => {
    const wrong: string[] = [];
    for (const { from, to, name } of WAYS) {
      const clips = [from, to].filter(({ surface }) => surface === "immersive" || surface === "clipColumn");
      const there = placed(to);
      const flight = flown(placed(from), there);
      const whole = Math.min(...clips.map((clip) => placed(clip).coverW));
      for (let ms = 0; ms <= FLIGHT_S * 1000; ms += 1000 / 60) {
        const at = during(flight, there, ms);
        const { x, y, width, height } = shadesOf(at);
        if (at.topShade > 0.001 && [x - at.coverX, y - at.coverY, width - at.coverW, height - at.coverH].some((past) => Math.abs(past) > 0.5)) wrong.push(`${name}: the shades at ${ms.toFixed(0)} ms`);
        if (clips.length === 1 && [from, to].some(({ surface }) => surface === "home") && at.coverW < 0.7 * whole && linesByClip(at.home) > 0) wrong.push(`${name}: its lines at ${ms.toFixed(0)} ms`);
      }
    }
    expect(wrong).toEqual([]);
  });

  /** Every frame of each way between the lyrics on the clip and another form, and of the ways left at any moment for another. */
  function* clipWays(): Generator<{ name: string; at: Measures; last: Measures | null; whole: boolean; beside: Measures | null }> {
    const frames = function* (name: string, flight: Flight, to: Measures, untilMs: number, whole: boolean, beside: Measures | null) {
      let last: Measures | null = null;
      for (let ms = 0; ms <= untilMs; ms += 1000 / 60) {
        const at = during(flight, to, ms);
        yield { name: `${name} at ${ms.toFixed(0)} ms`, at, last, whole, beside };
        last = at;
      }
    };
    const besideOf = (...forms: Measures[]) => forms.find((at) => at.beside > 0) ?? null;
    for (const { from, to, name } of WAYS) {
      if (from.surface !== "immersive" && to.surface !== "immersive") continue;
      const there = placed(to);
      yield* frames(name, flown(placed(from), there), there, FLIGHT_S * 1000, true, besideOf(there, placed(from)));
      if (from.size !== SIZES[from.surface][1] || to.size !== SIZES[to.surface][1]) continue;
      for (const turn of [80, 160, 240, 320, 420])
        for (const next of FORMS) {
          if (next === to.surface) continue;
          const then = placed({ surface: next, size: SIZES[next][1] });
          const first = flown(placed(from), there);
          const left = during(first, there, turn);
          const flight = flown(left, then, speeds(first, there, turn));
          yield { name: `${name} left at ${turn} ms for ${next}`, at: during(flight, then, 0), last: during(first, there, turn - 1000 / 60), whole: false, beside: besideOf(then, there, placed(from)) };
          yield* frames(`${name}, ${next} from ${turn} ms`, flight, then, FLIGHT_S * 1000, false, besideOf(then, there, placed(from)));
        }
    }
  }

  test("a_line_that_does_not_wrap_alike_on_the_clip_and_off_it_is_never_seen_twice", () => {
    const twice: string[] = [];
    for (const { name, at, whole, beside } of clipWays()) {
      if (!whole) continue;
      const other = Math.max(listSeen(at, beside), barSeen(at, false) * barLineAlpha(at.bar));
      if (captionSeen(at, false) > SEEN && other > SEEN) twice.push(`${name}: ${captionSeen(at, false).toFixed(2)} and ${other.toFixed(2)}`);
    }
    expect(twice).toEqual([]);
  });

  test("nor_does_it_come_over_the_edge_of_the_clip_that_is_the_bars_cover", () => {
    const over: string[] = [];
    let seen = 0;
    for (const { name, at, whole } of clipWays()) {
      if (!whole || at.bar === 0 || at.home > 0) continue;
      const line = barSeen(at, false) * barLineAlpha(at.bar);
      if (line <= SEEN) continue;
      seen += 1;
      // One of more rows than one fills its room: it begins where that does.
      const deep = at.coverX + at.coverW - at.textX;
      if (deep * line > 3) over.push(`${name}: by ${deep.toFixed(1)} px, ${line.toFixed(2)} seen`);
    }
    expect(over).toEqual([]);
    expect(seen).toBeGreaterThan(50);
  });

  test("one_that_does_is_there_all_the_way_but_to_the_list_beside_the_clip", () => {
    const gone: string[] = [];
    for (const { name, at, whole } of clipWays()) {
      if (!whole || at.beside > 0 || at.home > 0) continue;
      if (Math.max(captionSeen(at, true), listSeen(at, null), barSeen(at, true) * barLineAlpha(at.bar)) < 0.99) gone.push(name);
    }
    expect(gone).toEqual([]);
  });

  test("the_list_beside_the_clip_is_seen_only_past_it_and_the_clips_own_lines_only_on_it", () => {
    const over: string[] = [];
    const seen = { list: 0, caption: 0 };
    for (const { name, at, whole, beside } of clipWays()) {
      if (!whole || beside === null) continue;
      if (listSeen(at, beside) > SEEN) {
        seen.list += 1;
        const x = at.textX + listAside(at, beside);
        const deep = Math.min(at.coverX + at.coverW - x, at.coverY + at.coverH - beside.lyricsY);
        if (x + at.textW > at.w) over.push(`${name}: the list past the window`);
        // Its first letters, faint, as the edge goes by.
        if (deep > 0 && listSeen(at, beside) * deep > 6) over.push(`${name}: the list by ${deep.toFixed(1)} px`);
      }
      if (captionSeen(at, true) > SEEN) {
        seen.caption += 1;
        // As wide as they may be, in the middle of the clip.
        if (at.textW * captionFit(at) > at.coverW) over.push(`${name}: the lines`);
      }
    }
    expect(over).toEqual([]);
    expect(Math.min(seen.list, seen.caption)).toBeGreaterThan(50);
  });

  test("and_the_list_beside_the_clip_never_starts_nor_stops_at_once", () => {
    const wrong: string[] = [];
    const steps: number[] = [];
    for (const { name, at, last, whole, beside } of clipWays()) {
      if (last === null) steps.length = 0;
      if (!whole || beside === null || last === null) continue;
      steps.push(listAside(at, beside) - listAside(last, beside));
      const [was, is] = steps.slice(-2);
      // As the window's own side: the spring gathers speed by a small part of its way in each frame.
      if (steps.length > 1 && listSeen(at, beside) > SEEN && Math.abs(is - was) > 1.5 + 0.03 * Math.abs(beside.w - SIZES.immersive[name.includes("640,360") ? 0 : name.includes("1200,675") ? 2 : 1][0])) wrong.push(`${name}: ${was.toFixed(1)}, then ${is.toFixed(1)}`);
    }
    expect(wrong).toEqual([]);
  });

  test("and_none_of_them_comes_nor_goes_at_once_nor_jumps_while_it_is_seen", () => {
    const wrong: string[] = [];
    for (const { name, at, last, beside, whole } of clipWays()) {
      if (last === null) continue;
      for (const [what, seen] of Object.entries({ list: (at: Measures) => listSeen(at, beside), caption: (at: Measures) => captionSeen(at, true), wrapped: (at: Measures) => captionSeen(at, false), bar: (at: Measures) => barSeen(at, false) * barLineAlpha(at.bar) })) {
        const [is, was] = [seen(at), seen(last)];
        // Sooner only where the way itself is: turned back at once, or a clip so big that its edge goes by like that.
        if (Math.abs(is - was) > (whole && !name.includes("1200,675") ? 0.25 : 0.4)) wrong.push(`${name}: ${what} from ${was.toFixed(2)} to ${is.toFixed(2)}`);
        // The bar's line is there from its first moment, over the other one: how it goes is that one's.
        if (what !== "bar" && Math.min(is, was) > SEEN && Math.abs(at.textX - last.textX) > 70) wrong.push(`${name}: ${what} jumps by ${(at.textX - last.textX).toFixed(0)} px`);
      }
    }
    expect(wrong).toEqual([]);
  });

  test("at_rest_the_shades_are_from_edge_to_edge_whatever_the_clips_shape", () => {
    for (const ratio of [16 / 9, 4 / 3, 21 / 9, 9 / 16]) {
      const { x, y, width, height, scale } = shadesOf(placed({ surface: "immersive", size: [800, 450] }, { ratio }));
      expect([x, y, Math.round(width), Math.round(height), scale]).toEqual([0, 0, 800, 450, 1]);
    }
    expect(shadesOf(placed({ surface: "clipColumn", size: [600, 716] }))).toEqual({ x: 0, y: 0, width: 600, height: 338, scale: 1 });
  });

  test("the_clips_foot_melts_on_the_way_as_at_rest_and_never_all_of_it", () => {
    for (const { from, to, name } of WAYS) {
      if (from.surface !== "clipColumn" && to.surface !== "clipColumn") continue;
      const there = placed(to);
      const flight = flown(placed(from), there);
      for (let ms = 0; ms <= FLIGHT_S * 1000; ms += 1000 / 60) {
        const at = during(flight, there, ms);
        // On the screen: the picture is laid out for the form it goes to, and stretched.
        const [starts, ends] = meltOf(at, there.h).map((y) => (y * at.h) / there.h - at.coverY);
        expect([name, Math.abs(ends - at.coverH) < 0.01, starts > 0.6 * at.coverH]).toEqual([name, true, true]);
      }
    }
  });

  test("the_rule_is_what_keeps_them_apart", () => {
    const [column, bar, home] = [placed(ALL[1]), placed({ surface: "bar", size: [600, 70] }), placed({ surface: "home", size: [712, 470] })];
    const as = (from: Measures): Flight => ({ from, speed: {}, startedAtMs: 0 });
    expect(over(as(column), bar)).toContain("previous over speaker");
    expect(over(as(column), bar)).toContain("playPause over speaker");
    expect(over(as(home), column)).toContain("title over progress");
    expect(over(as(home), column)).toContain("artist over progress");
  });
});

describe("who leaps", () => {
  test("nobody_between_one_column_and_two_and_the_transport_never", () => {
    const [column, wide, bar] = [placed(ALL[1]), placed({ surface: "wide", size: [820, 560] }), placed({ surface: "bar", size: [600, 70] })];
    expect(leapersOf({ from: column, speed: {}, startedAtMs: 0 }, wide)).toEqual([]);
    expect(leapersOf({ from: wide, speed: {}, startedAtMs: 0 }, column)).toEqual([]);
    const flight = flown(column, bar);
    for (const ms of [0, 100, 300, 600]) expect(during(flight, bar, ms).transportX).toBe(during({ ...flight, leaps: [] }, bar, ms).transportX);
  });

  test("it_leaves_beside_the_row_it_is_in_and_comes_back_beside_the_one_it_goes_to", () => {
    const [column, bar] = [placed(ALL[1]), placed({ surface: "bar", size: [600, 70] })];
    const flight = flown(column, bar);
    // The progress leaps too: their row stays whole.
    const beside = (at: Measures) => [at.speakerX - at.progressX, at.speakerY - at.transportY, at.speakerSize];
    let gone = 0;
    let last = 1;
    for (let ms = 0; ms <= FLIGHT_S * 1000; ms += 1000 / 60) {
      const at = during(flight, bar, ms);
      if (at.speaker === 0) gone += 1;
      else beside(at).forEach((value, i) => expect(value).toBeCloseTo(beside(gone === 0 ? column : bar)[i], 6));
      // It never comes nor goes at once.
      expect(Math.abs(at.speaker - last)).toBeLessThan(0.25);
      last = at.speaker;
    }
    expect(gone).toBeGreaterThan(10);
    expect(last).toBeGreaterThan(0.95);
    expect(inksOf(during(flight, bar, FLIGHT_S * 1000)).map((ink) => ink.name)).toContain("speaker");
  });

  test("interrupted_a_piece_goes_on_from_where_it_is_and_as_seen_as_it_is", () => {
    const [column, bar] = [placed(ALL[1]), placed({ surface: "bar", size: [600, 70] })];
    const there = flown(column, bar);
    for (const turn of [30, 200, 560]) {
      const from = during(there, bar, turn);
      const back = flown(from, column, speeds(there, bar, turn));
      const now = during(back, column, 0);
      for (const name in column) expect(now[name]).toBeCloseTo(from[name], 6);
    }
  });
});
