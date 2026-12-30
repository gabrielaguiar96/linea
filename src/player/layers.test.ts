import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { FRONT, PANEL_RADIUS, clipLayer, cornersAt , holeAt } from "./layers";

test("nothing_is_over_an_ad_and_only_one_column_has_anything_over_the_clip", () => {
  for (const surface of ["immersive", "clipColumn"] as const) expect([clipLayer(surface, true), clipLayer(surface, false)]).toEqual([FRONT, undefined]);
  for (const surface of ["youtube", "column", "wide", "bar"] as const) expect(clipLayer(surface, true)).toBeUndefined();
});

test("the_video_has_the_windows_corners_where_it_reaches_them", () => {
  const window = { width: 800, height: 450 };
  expect(cornersAt({ x: 0, y: 0, ...window }, window, 0, 18)).toEqual([18, 18, 18, 18]);
  // The lyrics under it, an ad under the top bar, a clip of another shape and two columns.
  expect(cornersAt({ x: 0, y: 0, width: 600, height: 338 }, { width: 600, height: 716 }, 0, 18)).toEqual([18, 18, 0, 0]);
  expect(cornersAt({ x: 0, y: 48, width: 800, height: 450 }, { width: 800, height: 647 }, 0, 18)).toEqual([0, 0, 0, 0]);
  expect(cornersAt({ x: 100, y: 0, width: 600, height: 450 }, window, 0, 18)).toEqual([0, 0, 0, 0]);
  expect(cornersAt({ x: 16, y: 48, width: 582, height: 327 }, { width: 960, height: 530 }, 10, 18)).toEqual([10, 10, 10, 10]);
  expect(readFileSync(new URL("../tokens.css", import.meta.url), "utf8")).toContain(`--panel-radius: ${PANEL_RADIUS}px;`);
});

test("the background is open in the clip's place alone", () => {
  expect(holeAt({ x: 50, y: 0, width: 700, height: 450 }, { width: 800, height: 450 })).toBe(
    "polygon(evenodd,0px 0px,800px 0px,800px 450px,0px 450px,0px 0px,50px 0px,750px 0px,750px 450px,50px 450px,50px 0px)",
  );
});
