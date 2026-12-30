// The gallery: every screen the redesign draws, at the size its window has in that mode.
import type { DomFact, FirstLine, OpticGroup } from "./check";
import { LIST, NO_LYRICS, SEARCH } from "../../src/lib/look";

// `check` turns the measurement (contrast, optics, margins, English) into the gate of that shot;
// each visual task turns on its own and deletes the fixtures and shots it replaces.

export type Shot = {
  fixture: string;
  width: number;
  height: number;
  group: string;
  tones: ("dark" | "light" | "white" | "thumbnail")[];
  /** The measurement is the gate of this shot. */
  check: boolean;
  /** The PNG's name when one fixture is shot at a second size. */
  name?: string;
  /**
   * The optic groups the shot has (`data-optic`), whose margins are measured: a missing one, or one not
   * listed, fails the shot (`groupFailures`). The column and the no-lyrics screen have the top bar and the
   * bottom block; side by side, the idle screen, the YouTube mode and its lists only the top bar; the
   * dock none.
   */
  optics: OpticGroup[];
  /** What the shot's DOM must show that no pixel says (`domFailures`): a look, an accessible name, a missing control. */
  dom?: DomFact[];
  /**
   * How many rows the line above the current one wraps to, for a shot made for it (`aboveLineFailures`, which
   * every shot runs: the rows of it that fit always show, clear of the top fade); here it must also be there,
   * on these rows, and show.
   */
  above?: number;
  /**
   * The first line is current, clear of the top fade (`firstLineFailures`): in the slot above the anchor with
   * the second line at it, or, too tall for the slot, held at the fade's end with the second under the anchor.
   */
  first?: FirstLine;
  /** The volume's pill, open, as under the pointer. */
  volume?: "open";
  /** The clip in one column, with the lyrics on it or under it; without it, two columns. */
  form?: "immersive" | "clipColumn";
  /** An ad is on, and the window has room for it: the fixture's picture stands for it. */
  ad?: true;
  /** The clip's own shape, where it is not 16:9. */
  ratio?: number;
  /** Like and dislike are there: what the account thinks of the song, or that it is on its way out, or under an ad. */
  rating?: "none" | "liked" | "disliked" | "leaving" | "ad";
};

const BOTH: Shot["tones"] = ["dark", "light"];
/**
 * Both, and the generated near-white cover (`COVERS.white`): the veil's hardest case, on the screens whose
 * texts recede (the column's lines and aux, side by side, the bar's next line, the YouTube mode's lyrics
 * and its queue's orange reason, the lists over the column, the no-lyrics screen).
 */
const ALL: Shot["tones"] = ["dark", "light", "white"];
/**
 * The YouTube mode's, plus the generated 16:9 thumbnail with white areas behind the panel's top and the
 * info strip (`COVERS.thumbnail`): its floors measured on a thumbnail's own shape, where a square cover
 * would hide a blur model that takes the picture for another.
 */
const VIDEO: Shot["tones"] = ["dark", "light", "thumbnail"];
const ALL_VIDEO: Shot["tones"] = [...ALL, "thumbnail"];
const BAR_AND_BLOCK: OpticGroup[] = ["top-bar", "bottom-block"];
const BAR: OpticGroup[] = ["top-bar"];
const NONE: OpticGroup[] = [];

/** The backdrop a playing window wears, by the layout drawn. */
const wears = (look: "sharp" | "blurred"): DomFact[] => [{ selector: "[data-backdrop-look]", count: 1, attrs: { "data-backdrop-look": look } }];
/** The queue's current row: the equalizer alone, no ↑ ↓ ✕ (lote 2, frame 9). */
const CURRENT_ROW: DomFact[] = [
  { selector: ".row.is-current", count: 1 },
  { selector: ".row.is-current .row__now", count: 1, attrs: { role: "img" } },
  { selector: ".row.is-current [data-action=queueUp], .row.is-current [data-action=queueDown], .row.is-current [data-action=queueRemove]", count: 0 },
];
/** The pill of a sync preparing at 42%: the step whole in its name and title, the ring at 42. */
const PILL_AT_42 = "Sincronizando pelo áudio · preparando 42%";
/** The retry running (spec 5.2, item 6): its state on one row, `NO_LYRICS.statusRow` high, over the pill, still `NO_LYRICS.retry`. */
const RETRYING_ROW: DomFact[] = [
  { selector: ".nls__status[data-no-lyrics=retrying]", count: 1, height: NO_LYRICS.statusRow },
  { selector: "[data-action=retryLyrics]", count: 1, height: NO_LYRICS.retry },
];

const PILL_PERCENT: DomFact[] = [
  { selector: "[data-sync-status]", count: 1, attrs: { role: "status", "aria-label": PILL_AT_42, title: PILL_AT_42 } },
  { selector: "[data-sync-status] .pill__text", count: 1, text: "Sincronizando" },
  { selector: "[data-sync-status] [data-pill-percent]", count: 1, attrs: { "data-pill-percent": "42" } },
];

/** No lyrics in the YouTube mode, with three items to come: the sentence, one section's heading and its rows. */
const UP_NEXT_IN_PLACE: DomFact[] = [
  { selector: "[data-queue-intro]", count: 1, text: "Sem letra para esta música" },
  { selector: "[data-queue-section]", count: 1, attrs: { "data-queue-section": "next" } },
  { selector: "[data-queue-index]", count: 3 },
];
/** The channel shows in every row of the list: every queue row, and a result's from 240 px (its line's box; hidden, it has none). */
const RESULT_CHANNELS: DomFact = { selector: "[data-channel]", height: SEARCH.detailLine };
const QUEUE_CHANNELS: DomFact = { selector: "[data-channel]", height: LIST.detailLine };
/** How many of the search's six titles are cut: only the one made to be too long, at every width. */
const cutTitles = (count: number): DomFact[] => [{ selector: "[data-title][role=img]", count }];
/** The bar's second row: the current line's `end`, or the `next` one. */
const barRow = (is: "end" | "next", text?: string): DomFact[] => [{ selector: "[data-bar-row]", count: 1, attrs: { "data-bar-row": is }, ...(text === undefined ? {} : { text }) }];
/** An item that cannot play has one button, "Remover", and its row one more line; one with no title says so and no more. */
const BLOCKED_ROW: DomFact[] = [
  { selector: ".row.is-unplayable .row__controls button", count: 1, attrs: { "data-action": "queueRemove" }, text: "Remover" },
  { selector: ".row.is-unplayable .row__now", count: 0 },
  { selector: ".row.is-unplayable .row__reason", count: 1, text: "Só toca no YouTube" },
];
/** Four of the five items have a channel: the one with no title has nothing under it. */
const UNTITLED_ROW: DomFact[] = [
  { selector: "[data-queue-index='4'] .row__title", count: 1, text: "Vídeo do YouTube" },
  { selector: "[data-queue-index='4'] [data-channel], [data-queue-index='4'] .row__length", count: 0 },
];
/** Every button the app's top bar has while a song with a clip plays. */
const ALL_BUTTONS: DomFact[] = [{ selector: "[data-optic=top-bar] button", count: 9 }];
/** What the shots of the clip in one column share. */
const UNDER = { form: "clipColumn", group: "clip-column", check: true, optics: BAR_AND_BLOCK } as const satisfies Partial<Shot>;
const ON_IT = { form: "immersive", group: "immersive", check: true, optics: BAR_AND_BLOCK } as const satisfies Partial<Shot>;
/** The two lines on the clip, and no list under them; or neither, with a panel, an ad or nothing to sing. */
const CAPTIONS: DomFact[] = [
  { selector: "[data-caption=current]", count: 1 },
  { selector: "[data-caption=next]", count: 1 },
  { selector: "[data-lyrics-scroller]", count: 0 },
];
const NO_CAPTIONS: DomFact[] = [{ selector: "[data-caption], [data-lyrics-scroller]", count: 0 }];
const VOLUME_AT: (Omit<Shot, "tones" | "group" | "check" | "volume">)[] = [
  { fixture: "playing-volume", width: 348, height: 360, name: "volume-column", optics: BAR_AND_BLOCK },
  { fixture: "playing-volume", width: 320, height: 420, name: "volume-column-320", optics: BAR_AND_BLOCK },
  { fixture: "playing-volume", width: 600, height: 600, name: "volume-column-600", optics: BAR_AND_BLOCK },
  { fixture: "playing-wide-volume", width: 712, height: 520, name: "volume-wide", optics: BAR },
  { fixture: "playing-wide-volume", width: 700, height: 390, name: "volume-wide-small", optics: BAR },
  { fixture: "playing-wide-volume", width: 1440, height: 900, name: "volume-wide-1440", optics: BAR },
  { fixture: "dock-volume", width: 712, height: 70, name: "volume-bar", optics: NONE },
  { fixture: "dock", width: 360, height: 70, name: "volume-bar-360", optics: NONE },
  { fixture: "youtube-beside-lyrics", width: 960, height: 530, name: "volume-clip", optics: BAR },
  { fixture: "youtube-beside-lyrics", width: 799, height: 423, name: "volume-clip-row", optics: BAR },
  { fixture: "youtube-below-lyrics", width: 700, height: 650, name: "volume-clip-below", optics: BAR },
  { fixture: "youtube-below-lyrics", width: 640, height: 616, name: "volume-clip-below-640", optics: BAR },
  { fixture: "youtube-below-lyrics", width: 600, height: 716, name: "volume-clip-column", form: "clipColumn", optics: BAR_AND_BLOCK },
  { fixture: "youtube-below-lyrics", width: 480, height: 648, name: "volume-clip-column-480", form: "clipColumn", optics: BAR_AND_BLOCK },
  { fixture: "youtube-below-lyrics", width: 800, height: 450, name: "volume-immersive", form: "immersive", optics: BAR_AND_BLOCK },
  { fixture: "nolyrics", width: 320, height: 488, name: "volume-nolyrics", optics: BAR_AND_BLOCK },
  { fixture: "home-song", width: 820, height: 560, name: "volume-home", optics: BAR },
  { fixture: "home-song", width: 360, height: 560, name: "volume-home-360", optics: BAR },
];
const VOLUMES: Shot[] = [
  ...VOLUME_AT.flatMap((shot): Shot[] => [
    { ...shot, group: "volume", tones: ["dark"], check: true },
    { ...shot, group: "volume", tones: BOTH, check: true, name: `${shot.name}-open`, volume: "open" },
  ]),
  { fixture: "playing-muted", width: 348, height: 360, group: "volume", tones: BOTH, check: true, optics: BAR_AND_BLOCK, volume: "open" },
  // Nobody knows its level yet: the speaker is as one that sounds, and the pill has the level's place with nothing in it.
  { fixture: "playing-volume-unasked", width: 348, height: 360, group: "volume", tones: ["dark"], check: true, optics: BAR_AND_BLOCK, dom: [{ selector: "[data-volume=unasked]", count: 1 }] },
  { fixture: "playing-volume-unasked", width: 348, height: 360, group: "volume", tones: BOTH, check: true, optics: BAR_AND_BLOCK, name: "playing-volume-unasked-open", volume: "open" },
  { fixture: "playing-no-volume", width: 348, height: 360, group: "volume", tones: BOTH, check: true, optics: BAR_AND_BLOCK, dom: [{ selector: "[data-volume]", count: 0 }] },
];
/** Like and dislike, at the sizes of the approved drawing (2026-12-29), and at the least ones. */
const RATE_AT: (Omit<Shot, "tones" | "group" | "check" | "rating">)[] = [
  { fixture: "playing-rated", width: 600, height: 600, name: "rate-column", optics: BAR_AND_BLOCK },
  { fixture: "playing-wide-rated", width: 820, height: 560, name: "rate-wide", optics: BAR },
  { fixture: "youtube-beside-lyrics", width: 960, height: 530, name: "rate-clip", optics: BAR },
  { fixture: "youtube-beside-lyrics", width: 799, height: 423, name: "rate-clip-row", optics: BAR },
  { fixture: "dock-rated", width: 712, height: 70, name: "rate-bar", optics: NONE },
];
/** There, and pressed or not as `rating` says. */
const pressed = (like: boolean, dislike: boolean): DomFact[] => [
  { selector: "[data-rate=like]", count: 1, attrs: { "aria-pressed": String(like), "aria-label": "Gostei", title: like ? "Tirar o gostei" : "Gostei" } },
  { selector: "[data-rate=dislike]", count: 1, attrs: { "aria-pressed": String(dislike), "aria-label": "Não gostei", title: dislike ? "Tirar o não gostei" : "Não gostei" } },
];
const NO_RATES: DomFact[] = [{ selector: "[data-rate]", count: 0 }];
const RATES: Shot[] = [
  ...RATE_AT.flatMap((shot): Shot[] => [
    { ...shot, group: "rating", tones: ["dark"], check: true, name: `${shot.name}-none`, rating: "none", dom: pressed(false, false) },
    { ...shot, group: "rating", tones: BOTH, check: true, name: `${shot.name}-liked`, rating: "liked", dom: pressed(true, false) },
    { ...shot, group: "rating", tones: ["dark"], check: true, name: `${shot.name}-leaving`, rating: "leaving", dom: pressed(false, true) },
    // In one column the ad has the lyrics' place, whose checks then find none.
    { ...shot, group: "rating", tones: ["dark"], check: shot.name !== "rate-column", name: `${shot.name}-ad`, rating: "ad", dom: [{ selector: "[data-rate]:disabled", count: 2 }] },
  ]),
  // The clip in one column: over it, where the cover's column has them, and under it; in an ad, in the room the window has for them.
  ...(["immersive", "clipColumn"] as const).flatMap((form): Shot[] => {
    const [width, height, tall] = form === "immersive" ? [800, 450, 647] : [600, 716, 764];
    const shot = { fixture: "youtube-below-lyrics", width, form, group: "rating", check: true, optics: BAR_AND_BLOCK } as const;
    return [
      { ...shot, height, tones: BOTH, name: `rate-${form}-liked`, rating: "liked", dom: pressed(true, false) },
      { ...shot, height, tones: ["dark"], name: `rate-${form}-leaving`, rating: "leaving", dom: pressed(false, true) },
      { ...shot, height, tones: ["dark"], name: `rate-${form}-volume`, rating: "liked", volume: "open", dom: [{ selector: ".rates[inert]", count: 0 }] },
      { ...shot, height: tall, tones: ["dark"], ad: true, name: `rate-${form}-ad`, rating: "ad", dom: [{ selector: "[data-rate]:disabled", count: 2 }] },
    ];
  }),
  { fixture: "playing-rated", width: 320, height: 420, group: "rating", tones: ["dark"], check: true, name: "rate-column-320", rating: "liked", optics: BAR_AND_BLOCK, dom: pressed(true, false) },
  { fixture: "playing-wide-rated", width: 700, height: 390, group: "rating", tones: ["dark"], check: true, name: "rate-wide-small", rating: "liked", optics: BAR, dom: pressed(true, false) },
  { fixture: "nolyrics-clip-choice", width: 320, height: 488, group: "rating", tones: BOTH, check: true, name: "rate-nolyrics", rating: "liked", optics: BAR_AND_BLOCK, dom: pressed(true, false) },
  { fixture: "dock-rated", width: 430, height: 70, group: "rating", tones: ["dark"], check: true, name: "rate-bar-430", rating: "liked", optics: NONE, dom: pressed(true, false) },
  { fixture: "dock-rated", width: 429, height: 70, group: "rating", tones: ["dark"], check: true, name: "rate-bar-429", rating: "liked", optics: NONE, dom: NO_RATES },
  // The pill opens over them where they are in the speaker's row, and they leave it to it.
  { fixture: "dock-rated", width: 712, height: 70, group: "rating", tones: ["dark"], check: true, name: "rate-bar-volume", rating: "liked", volume: "open", optics: NONE, dom: [{ selector: ".rates[inert]", count: 1 }] },
  { fixture: "playing-rated", width: 600, height: 600, group: "rating", tones: ["dark"], check: true, name: "rate-column-volume", rating: "liked", volume: "open", optics: BAR_AND_BLOCK, dom: [{ selector: ".rates[inert]", count: 0 }] },
];

export const SHOTS: Shot[] = [
  // The column (screen 1) and the lyrics' states in it (screen 7): measured, the gate of Task 3.
  { fixture: "playing-column", width: 380, height: 600, group: "column", tones: ALL, check: true, optics: BAR_AND_BLOCK, dom: wears("sharp") },
  { fixture: "playing-resolving", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-unsynced", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-instrumental", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-words", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-syncing", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-sync-done", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-aux", width: 380, height: 600, group: "column", tones: ALL, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-nocover", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  // A current line on six rows.
  { fixture: "playing-long", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  // A current line on three rows.
  { fixture: "playing-three-rows", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  // The owner's window of 2026-12-24, as wide as tall: every line on two or three rows of the biggest type. The lines go from
  // the top bar to the bottom block, and melt at both ends.
  { fixture: "playing-square", width: 600, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-rtl", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  // The first line current (nothing above it): in the slot above the anchor, the second line at it.
  { fixture: "playing-first", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK, first: "slot" },
  // The start's other cases: a first line too tall for the slot (held at the fade's end), one with aux lines
  // (too tall for the column's slot too), right to left, and the instrumental intro (the dots are the first
  // row, in the slot; the first line at the anchor).
  { fixture: "playing-first-long", width: 380, height: 600, group: "column", tones: ["dark"], check: true, optics: BAR_AND_BLOCK, first: "held" },
  { fixture: "playing-first-aux", width: 380, height: 600, group: "column", tones: ["dark"], check: true, optics: BAR_AND_BLOCK, first: "held" },
  // Joined letters: a dimmed line is one even white, with no lighter stroke where a letter meets the next.
  { fixture: "playing-arabic", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-first-rtl", width: 380, height: 600, group: "column", tones: ["dark"], check: true, optics: BAR_AND_BLOCK, first: "slot" },
  { fixture: "playing-intro", width: 380, height: 600, group: "column", tones: ["dark"], check: true, optics: BAR_AND_BLOCK, first: "slot" },
  // Side by side (screen 2) and the switch between it and the column (screen 3): measured, the gate of Task 4.
  { fixture: "playing-wide", width: 820, height: 560, group: "wide", tones: ALL, check: true, optics: BAR, dom: wears("blurred") },
  { fixture: "playing-wide-syncing", width: 820, height: 560, group: "wide", tones: BOTH, check: true, optics: BAR },
  { fixture: "playing-wide-long", width: 820, height: 560, group: "wide", tones: BOTH, check: true, optics: BAR },
  // No artist: its line stays, so the band under the controls stays at 10% of the height.
  { fixture: "playing-wide-no-artist", width: 820, height: 560, group: "wide", tones: ["dark"], check: true, optics: BAR },
  { fixture: "playing-wide-short", width: 820, height: 300, group: "wide", tones: BOTH, check: true, optics: BAR_AND_BLOCK, dom: wears("sharp") },
  { fixture: "playing-wide-first", width: 820, height: 560, group: "wide", tones: BOTH, check: true, optics: BAR, first: "slot" },
  // Bigger windows (spec 10.3): the cover grows with them, and no band is left empty.
  { fixture: "playing-wide-arabic", width: 820, height: 560, group: "wide", tones: ["dark"], check: true, optics: BAR },
  { fixture: "playing-wide", width: 1280, height: 800, group: "wide", tones: BOTH, check: true, name: "playing-wide-1280x800", optics: BAR },
  { fixture: "playing-wide", width: 1440, height: 900, group: "wide", tones: ALL, check: true, name: "playing-wide-1440x900", optics: BAR },
  // Deep in the song, the lines before the current one go up to the top of the lyrics and melt there (`topGapFailures`).
  { fixture: "playing-wide-deep", width: 960, height: 480, group: "wide", tones: BOTH, check: true, name: "playing-wide-deep-960", optics: BAR },
  { fixture: "playing-wide-deep", width: 1100, height: 531, group: "wide", tones: ["dark"], check: true, name: "playing-wide-deep-1100", optics: BAR },
  { fixture: "playing-wide-deep", width: 712, height: 480, group: "wide", tones: ["dark"], check: true, name: "playing-wide-deep-712", optics: BAR },
  { fixture: "playing-wide-deep", width: 1440, height: 900, group: "wide", tones: ["dark"], check: true, optics: BAR },
  // The volume, open and with none to change, in every form: at the sizes of its drawing (direction A), the least ones, and
  // where the drawing has none: under a small cover, by the clip, with no lyrics, in Home's bar and with an ad.
  ...VOLUMES,
  ...RATES,
  // The surface by the width: the column up to 639 px, side by side from 640.
  { fixture: "playing-auto", width: 600, height: 560, group: "switch", tones: BOTH, check: true, name: "playing-auto-600", optics: BAR_AND_BLOCK },
  { fixture: "playing-auto", width: 640, height: 560, group: "switch", tones: BOTH, check: true, name: "playing-auto-640", optics: BAR },
  { fixture: "playing-auto", width: 700, height: 560, group: "switch", tones: ALL, check: true, name: "playing-auto-700", optics: BAR },
  { fixture: "playing-auto", width: 760, height: 560, group: "switch", tones: BOTH, check: true, name: "playing-auto-760", optics: BAR },
  // The bar (screen 4) and the locked bar with nothing playing: measured, the gate of Task 5.
  { fixture: "dock", width: 420, height: 70, group: "dock", tones: ALL, check: true, optics: NONE, dom: barRow("end", "place") },
  // A line longer than the bar's room ends in the row under it, however many pieces it is in and with no line after it;
  // one that fits has the next line there. "Everything falls into place" fits from 600 px, "Everyone to a season" from 460.
  { fixture: "dock-long", width: 420, height: 70, group: "dock", tones: BOTH, check: true, optics: NONE, dom: barRow("end") },
  { fixture: "dock-long-words", width: 420, height: 70, group: "dock", tones: ALL, check: true, optics: NONE, dom: barRow("end", "place when the choir sings") },
  { fixture: "dock-long-last", width: 420, height: 70, group: "dock", tones: BOTH, check: true, optics: NONE, dom: barRow("end", "place at the end of the night") },
  { fixture: "dock-short", width: 460, height: 70, group: "dock", tones: ALL, check: true, optics: NONE, dom: barRow("next", "Everything falls into place") },
  ...[320, 360].flatMap((width): Shot[] => [
    { fixture: "dock", width, height: 70, group: "dock", tones: BOTH, check: true, name: `dock-${width}`, optics: NONE, dom: barRow("end") },
    { fixture: "dock-rtl", width, height: 70, group: "dock", tones: BOTH, check: true, name: `dock-rtl-${width}`, optics: NONE, dom: [...barRow("end"), { selector: ".bar-line", count: 2, attrs: { dir: "rtl" } }] },
  ]),
  { fixture: "dock-arabic", width: 460, height: 70, group: "dock", tones: BOTH, check: true, optics: NONE, dom: [{ selector: ".bar-line", count: 2, attrs: { lang: "ar" } }] },
  // Too low for a second row: the line in one, with "…".
  { fixture: "dock-long", width: 420, height: 54, group: "dock", tones: ["dark"], check: true, name: "dock-long-low", optics: NONE, dom: [{ selector: ".bar-line", count: 1 }] },
  { fixture: "dock-wide", width: 820, height: 70, group: "dock", tones: ALL, check: true, optics: NONE, dom: barRow("next") },
  { fixture: "dock-instrumental", width: 420, height: 70, group: "dock", tones: BOTH, check: true, optics: NONE },
  { fixture: "dock-idle", width: 420, height: 70, group: "dock", tones: BOTH, check: true, optics: NONE },
  // On the browser's video: one line, whole, over the blurred cover. At 480 x 108, a screen of 1.5 on Linux.
  { fixture: "attached", width: 320, height: 72, group: "attached", tones: ALL, check: true, optics: NONE },
  { fixture: "attached", width: 480, height: 108, group: "attached", tones: ["dark"], check: true, name: "attached-480", optics: NONE },
  { fixture: "attached-long", width: 320, height: 72, group: "attached", tones: BOTH, check: true, optics: NONE },
  { fixture: "attached-rtl", width: 320, height: 72, group: "attached", tones: ["dark"], check: true, optics: NONE },
  { fixture: "attached-words", width: 320, height: 72, group: "attached", tones: ALL, check: true, optics: NONE },
  { fixture: "attached-instrumental", width: 320, height: 72, group: "attached", tones: ["dark"], check: true, optics: NONE },
  { fixture: "attached-loading", width: 320, height: 72, group: "attached", tones: ["dark"], check: true, optics: NONE },
  // The YouTube mode (screens 8, 9 and 11): one background, the video under the bar, the info strip and
  // the player's states in it. Measured, the gate of Task 7.
  // Beside the video at the heights that hug the content (`besideHeight`, spec 10.1): the default window, a
  // wider one and the narrowest ones.
  { fixture: "youtube-beside-lyrics", width: 960, height: 480, group: "youtube", tones: ALL_VIDEO, check: true, optics: BAR, above: 1 },
  { fixture: "youtube-beside-lyrics", width: 1100, height: 531, group: "youtube", tones: BOTH, check: true, name: "youtube-beside-lyrics-1100", optics: BAR, above: 1 },
  { fixture: "youtube-beside-lyrics", width: 799, height: 423, group: "youtube", tones: BOTH, check: true, name: "youtube-beside-lyrics-799", optics: BAR, above: 1 },
  { fixture: "youtube-beside-lyrics", width: 760, height: 423, group: "youtube", tones: BOTH, check: true, name: "youtube-beside-lyrics-760", optics: BAR, above: 2 },
  // Windows that cannot change (full screen, maximized, a window manager that refuses the size): the
  // controls stacked under the progress, the owner's 960 x 600 first.
  { fixture: "youtube-beside-lyrics", width: 960, height: 600, group: "youtube", tones: BOTH, check: true, name: "youtube-beside-lyrics-960x600", optics: BAR, above: 1 },
  { fixture: "youtube-beside-lyrics", width: 1280, height: 720, group: "youtube", tones: BOTH, check: true, name: "youtube-beside-lyrics-1280x720", optics: BAR, above: 1 },
  { fixture: "youtube-beside-lyrics", width: 1280, height: 800, group: "youtube", tones: BOTH, check: true, name: "youtube-beside-lyrics-1280x800", optics: BAR, above: 1 },
  { fixture: "youtube-beside-lyrics", width: 1440, height: 900, group: "youtube", tones: ALL_VIDEO, check: true, name: "youtube-beside-lyrics-1440x900", optics: BAR, above: 1 },
  // Deep in the song, the lines before the current one go up to the top bar and melt there (`topGapFailures`): the
  // default window, a wider one, the narrowest panel, below the video, and with the pill in its band.
  { fixture: "youtube-beside-deep", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, name: "youtube-beside-deep-960", optics: BAR },
  { fixture: "youtube-beside-deep", width: 1100, height: 531, group: "youtube", tones: ["dark"], check: true, name: "youtube-beside-deep-1100", optics: BAR },
  { fixture: "youtube-beside-deep", width: 760, height: 423, group: "youtube", tones: ["dark"], check: true, name: "youtube-beside-deep-760", optics: BAR },
  { fixture: "youtube-beside-deep", width: 712, height: 662, group: "youtube", tones: ["dark"], check: true, name: "youtube-below-deep-712", optics: BAR },
  { fixture: "youtube-beside-deep-pill", width: 960, height: 480, group: "youtube", tones: ["dark"], check: true, optics: BAR },
  { fixture: "youtube-beside-deep", width: 1440, height: 900, group: "youtube", tones: ["dark"], check: true, optics: BAR },
  { fixture: "youtube-failed", width: 960, height: 600, group: "youtube", tones: BOTH, check: true, name: "youtube-failed-960x600", optics: BAR },
  { fixture: "youtube-beside-first", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR, first: "slot" },
  // A first line that wraps there (the default one): held at the fade's end, the second under the anchor.
  { fixture: "youtube-beside-first-long", width: 960, height: 480, group: "youtube", tones: ["dark"], check: true, optics: BAR, first: "held" },
  // The line above the current one on two and three rows (the owner's screenshot, the Mac CI's capture): its
  // last rows show at the top of the lyrics, its first ones are hidden whole, at 960 x 480 and at the
  // Mac CI's 810 x 423.
  { fixture: "youtube-above-two", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR, above: 2 },
  { fixture: "youtube-above-three", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR, above: 3 },
  { fixture: "youtube-above-two", width: 810, height: 423, group: "youtube", tones: BOTH, check: true, name: "youtube-above-two-810", optics: BAR, above: 2 },
  { fixture: "youtube-above-three", width: 810, height: 423, group: "youtube", tones: BOTH, check: true, name: "youtube-above-three-810", optics: BAR, above: 3 },
  { fixture: "youtube-below-lyrics", width: 700, height: 650, group: "youtube", tones: VIDEO, check: true, optics: BAR },
  // The widest window below the video, at its least height: the video 16 px from each side, the type
  // from the panel's height (`BELOW_TYPE`): the line before and the next show with the current one.
  { fixture: "youtube-below-lyrics", width: 759, height: 683, group: "youtube", tones: BOTH, check: true, name: "youtube-below-lyrics-759", optics: BAR, above: 1 },
  { fixture: "youtube-lyrics-unsynced", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-lyrics-syncing", width: 960, height: 480, group: "youtube", tones: VIDEO, check: true, optics: BAR },
  // A sync that knows its percent (preparing the model, 42%): the pill's ring is filled to it.
  { fixture: "youtube-lyrics-syncing-percent", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR, dom: PILL_PERCENT },
  { fixture: "youtube-sync-done", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-loading", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-consent", width: 960, height: 480, group: "youtube", tones: ["dark"], check: true, optics: BAR },
  { fixture: "youtube-failed", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-blocked", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-min", width: 640, height: 616, group: "youtube", tones: BOTH, check: true, optics: BAR, above: 1 },
  // A current line on four rows fills the area: whole to its foot, never melting there.
  { fixture: "youtube-min-tall", width: 640, height: 616, group: "youtube", tones: ["dark"], check: true, optics: BAR, dom: [{ selector: ".yt__panel [data-lyrics-scroller]", count: 1, attrs: { "data-fade-bottom": "0" } }] },
  { fixture: "youtube-lyrics-resolving", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR },
  // No lyrics: the sentence and what comes next, beside the video and below it, and the sentence alone.
  { fixture: "youtube-nolyrics", width: 960, height: 480, group: "youtube", tones: VIDEO, check: true, optics: BAR, dom: UP_NEXT_IN_PLACE },
  { fixture: "youtube-nolyrics", width: 700, height: 650, group: "youtube", tones: BOTH, check: true, name: "youtube-nolyrics-below", optics: BAR, dom: UP_NEXT_IN_PLACE },
  { fixture: "youtube-nolyrics-alone", width: 960, height: 480, group: "youtube", tones: ["dark"], check: true, optics: BAR, dom: [{ selector: "[data-queue-index]", count: 0 }] },
  { fixture: "youtube-lyrics-stalled", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-lyrics-retrying", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-long", width: 960, height: 480, group: "youtube", tones: BOTH, check: true, optics: BAR },
  // The clip in one column with the lyrics under it (approved on 2026-12-29), at its first size, at the narrowest and widest
  // ones, and with what may take the lyrics' place or be said of the song.
  { ...UNDER, fixture: "youtube-below-lyrics", width: 600, height: 716, tones: ALL_VIDEO, name: "clip-column-lyrics", above: 1 },
  { ...UNDER, fixture: "youtube-below-lyrics", width: 480, height: 648, tones: BOTH, name: "clip-column-lyrics-480", above: 1 },
  { ...UNDER, fixture: "youtube-below-lyrics", width: 639, height: 737, tones: BOTH, name: "clip-column-lyrics-639", above: 1 },
  { ...UNDER, fixture: "youtube-below-lyrics", width: 600, height: 900, tones: ["dark"], name: "clip-column-lyrics-900" },
  { ...UNDER, fixture: "youtube-below-lyrics", width: 480, height: 624, tones: ["dark"], name: "clip-column-lyrics-624" },
  { ...UNDER, fixture: "youtube-min-tall", width: 600, height: 716, tones: ["dark"], name: "clip-column-five-rows" },
  { ...UNDER, fixture: "youtube-below-lyrics", width: 600, height: 764, tones: BOTH, name: "clip-column-ad", ad: true },
  ...([["lyrics-syncing", VIDEO], ["loading", BOTH], ["failed", BOTH], ["blocked", BOTH], ["lyrics-resolving", BOTH], ["nolyrics", BOTH], ["nolyrics-alone", ["dark"]], ["lyrics-stalled", BOTH], ["long", BOTH], ["below-queue", BOTH], ["below-search", BOTH]] as [string, Shot["tones"]][]).map(
    ([state, tones]): Shot => ({ ...UNDER, fixture: `youtube-${state}`, width: 600, height: 716, tones, name: `clip-column-${state.replace("below-", "")}` }),
  ),
  // And with the lyrics on it, the same: at its first size, its least and a big one; a line on two rows, word by word and
  // the dots; what the pill says there; a clip of another shape; and the room for an ad, with the queue beside it too.
  { ...ON_IT, fixture: "youtube-below-lyrics", width: 800, height: 450, tones: ALL_VIDEO, name: "immersive-lyrics", dom: CAPTIONS },
  { ...ON_IT, fixture: "youtube-below-lyrics", width: 640, height: 360, tones: BOTH, name: "immersive-lyrics-640", dom: CAPTIONS },
  { ...ON_IT, fixture: "youtube-below-lyrics", width: 1280, height: 720, tones: BOTH, name: "immersive-lyrics-1280", dom: CAPTIONS },
  { ...ON_IT, fixture: "youtube-below-lyrics", width: 800, height: 450, tones: BOTH, name: "immersive-4x3", ratio: 4 / 3, dom: CAPTIONS },
  { ...ON_IT, fixture: "youtube-below-lyrics", width: 800, height: 450, tones: BOTH, name: "immersive-9x16", ratio: 9 / 16, dom: CAPTIONS },
  { ...ON_IT, fixture: "youtube-below-lyrics", width: 800, height: 647, tones: BOTH, name: "immersive-ad", ad: true, dom: NO_CAPTIONS },
  { ...ON_IT, fixture: "youtube-below-queue", width: 800, height: 467, tones: BOTH, name: "immersive-ad-queue", ad: true, dom: NO_CAPTIONS },
  ...([["min-tall", BOTH, CAPTIONS], ["words", BOTH, CAPTIONS], ["instrumental", BOTH, undefined], ["beside-deep", BOTH, CAPTIONS], ["lyrics-syncing", VIDEO, NO_CAPTIONS], ["beside-deep-pill", BOTH, CAPTIONS], ["loading", BOTH, undefined], ["failed", BOTH, NO_CAPTIONS], ["blocked", BOTH, undefined], ["lyrics-resolving", BOTH, NO_CAPTIONS], ["nolyrics", BOTH, NO_CAPTIONS], ["lyrics-unsynced", BOTH, NO_CAPTIONS], ["lyrics-stalled", BOTH, NO_CAPTIONS], ["lyrics-retrying", ["dark"], NO_CAPTIONS], ["long", BOTH, undefined], ["below-queue", BOTH, NO_CAPTIONS], ["below-search", BOTH, NO_CAPTIONS]] as [string, Shot["tones"], DomFact[] | undefined][]).map(
    ([state, tones, dom]): Shot => ({ ...ON_IT, fixture: `youtube-${state}`, width: 800, height: 450, tones, name: `immersive-${state.replace("below-", "")}`, dom }),
  ),
  // The queue and the search (screens 9 and 10), in the YouTube mode at the mode's sizes and over the
  // column and side by side: loose rows, measured, the gate of Task 8. The lists scroll and fade at their
  // ends: what the scroll hides, or the fade leaves clear, is not measured (`measuredPart`).
  { fixture: "youtube-beside-search", width: 810, height: 423, group: "lists", tones: BOTH, check: true, optics: BAR, dom: [...cutTitles(1), RESULT_CHANNELS] },
  // The narrowest panel beside the video (248 px at 760 wide): its 224 px rows, the ＋ beside a title of one line or two.
  { fixture: "youtube-beside-search", width: 760, height: 423, group: "lists", tones: BOTH, check: true, name: "youtube-beside-search-760", optics: BAR, dom: cutTitles(1) },
  // In the queue no title is cut there.
  { fixture: "youtube-beside-queue", width: 760, height: 423, group: "lists", tones: BOTH, check: true, name: "youtube-beside-queue-760", optics: BAR, dom: [{ selector: ".row__title [role=img]", count: 0 }, QUEUE_CHANNELS, ...BLOCKED_ROW, ...UNTITLED_ROW] },
  { fixture: "youtube-beside-queue", width: 810, height: 423, group: "lists", tones: ALL_VIDEO, check: true, optics: BAR },
  // The default window (960 x 480) with the queue beside the video: its section titles and ↑ ↓ ✕ at the
  // panel's top, over the thumbnail's white area.
  { fixture: "youtube-beside-queue", width: 960, height: 480, group: "lists", tones: VIDEO, check: true, name: "youtube-beside-queue-960", optics: BAR },
  { fixture: "youtube-below-search", width: 700, height: 650, group: "lists", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-below-queue", width: 700, height: 650, group: "lists", tones: VIDEO, check: true, optics: BAR, dom: CURRENT_ROW },
  { fixture: "youtube-below-search", width: 640, height: 616, group: "lists", tones: BOTH, check: true, name: "youtube-below-search-min", optics: BAR },
  { fixture: "youtube-search-searching", width: 810, height: 423, group: "lists", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-search-nothing", width: 810, height: 423, group: "lists", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-search-offline", width: 810, height: 423, group: "lists", tones: BOTH, check: true, optics: BAR },
  { fixture: "youtube-search-changed", width: 810, height: 423, group: "lists", tones: BOTH, check: true, optics: BAR },
  { fixture: "playing-search", width: 380, height: 600, group: "column", tones: ALL, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-wide-search", width: 820, height: 560, group: "wide", tones: BOTH, check: true, optics: BAR },
  // The narrowest side by side: the lists in the lyrics' 262 px.
  { fixture: "playing-wide-search", width: 640, height: 560, group: "wide", tones: BOTH, check: true, name: "playing-wide-search-640", optics: BAR, dom: [...cutTitles(1), RESULT_CHANNELS] },
  { fixture: "playing-wide-queue", width: 640, height: 560, group: "wide", tones: BOTH, check: true, name: "playing-wide-queue-640", optics: BAR },
  // Linea's queue in the regular window (its ≡), over the column, side by side, no lyrics and nothing playing.
  { fixture: "playing-queue", width: 380, height: 600, group: "column", tones: ALL, check: true, optics: BAR_AND_BLOCK, dom: [...CURRENT_ROW, ...BLOCKED_ROW, ...UNTITLED_ROW] },
  ...[320, 360].map((width): Shot => ({ fixture: "playing-queue", width, height: 600, group: "column", tones: BOTH, check: true, name: `playing-queue-${width}`, optics: BAR_AND_BLOCK, dom: [...CURRENT_ROW, ...BLOCKED_ROW, ...UNTITLED_ROW] })),
  // It went past one that does not play, which is in "Played", dimmed; and it stopped at one.
  { fixture: "playing-queue-skipped", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK, dom: BLOCKED_ROW },
  { fixture: "playing-queue-blocked", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK, dom: BLOCKED_ROW },
  // "Autoplay": the similar songs after the chosen ones, and the section with none.
  { fixture: "queue-automatic", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "queue-automatic", width: 820, height: 560, group: "wide", tones: BOTH, check: true, name: "queue-automatic-wide", optics: BAR },
  { fixture: "youtube-queue-automatic", width: 960, height: 530, group: "lists", tones: ["dark"], check: true, optics: BAR },
  ...(["loading", "empty", "failed", "off"] as const).map((state): Shot => ({ fixture: `queue-automatic-${state}`, width: 380, height: 600, group: "column", tones: ["dark"], check: true, optics: BAR_AND_BLOCK })),
  // "Music | Video" at the widths where the bar has the least room for it.
  ...[320, 360, 379, 380, 400, 401].map((width): Shot => ({ fixture: "playing-clip-choice", width, height: 600, group: "column", tones: ["dark"], check: true, name: `playing-clip-choice-${width}`, optics: BAR_AND_BLOCK })),
  // The same with the house, as the app has it: ten buttons, in their groups, in the narrowest windows.
  ...[320, 360].flatMap((width): Shot[] => [
    { fixture: "playing-all-buttons", width, height: 600, group: "column", tones: BOTH, check: true, name: `playing-all-buttons-${width}`, optics: BAR_AND_BLOCK, dom: ALL_BUTTONS },
    { fixture: "playing-no-choice", width, height: 600, group: "column", tones: ["dark"], check: true, name: `playing-no-choice-${width}`, optics: BAR_AND_BLOCK },
  ]),
  { fixture: "playing-all-buttons", width: 380, height: 600, group: "column", tones: ["dark"], check: true, name: "playing-all-buttons-380", optics: BAR_AND_BLOCK, dom: ALL_BUTTONS },
  { fixture: "nolyrics-all-buttons", width: 320, height: 488, group: "nolyrics", tones: ["dark"], check: true, optics: BAR_AND_BLOCK },
  { fixture: "nolyrics-clip-choice", width: 320, height: 488, group: "nolyrics", tones: ["dark"], check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-queue-empty", width: 380, height: 600, group: "column", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "playing-wide-queue", width: 820, height: 560, group: "wide", tones: BOTH, check: true, optics: BAR },
  // Nothing playing (screen 5) and no lyrics (screen 6), the mini-player at its content's height
  // (`COMPACT_SIZES`: 252, 488, 528 with a panel open and 539 with "Try again"): measured, the gate of Task 6.
  // The search over both is measured too (Task 8).
  // Linea's Home, at the size it opens and at each number of covers in a row.
  { fixture: "home", width: 712, height: 470, group: "home", tones: BOTH, check: true, optics: BAR },
  { fixture: "home", width: 440, height: 560, group: "home", tones: ["dark"], check: true, name: "home-440", optics: BAR },
  { fixture: "home-signed-in", width: 360, height: 420, group: "home", tones: ["dark"], check: true, name: "home-360", optics: BAR },
  // The account's "…", last in the bar, and without one, at the owner's size and in the narrowest window.
  // Pictures only: the window's edge cuts the second shelf's words as the list scrolls (the gate is on the other sizes).
  { fixture: "home", width: 820, height: 560, group: "home", tones: ["dark"], check: false, name: "home-820", optics: BAR },
  { fixture: "home-grid", width: 820, height: 560, group: "home", tones: ["dark"], check: false, name: "home-account-820", optics: BAR, dom: [{ selector: "[data-optic=top-bar] [data-action=account]", count: 1 }] },
  { fixture: "home", width: 360, height: 470, group: "home", tones: ["dark"], check: false, name: "home-360-470", optics: BAR, dom: [{ selector: "[data-optic=top-bar] [data-action=account]", count: 1 }] },
  { fixture: "home-grid", width: 360, height: 470, group: "home", tones: ["dark"], check: false, name: "home-account-360", optics: BAR },
  { fixture: "home-song-account", width: 360, height: 470, group: "home", tones: ["dark"], check: true, name: "home-song-account-360", optics: BAR },
  { fixture: "home", width: 1280, height: 800, group: "home", tones: ["dark"], check: true, name: "home-1280", optics: BAR },
  { fixture: "home-song", width: 712, height: 470, group: "home", tones: BOTH, check: true, optics: BAR },
  { fixture: "home-signed-in", width: 960, height: 600, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-found", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-found-nothing", width: 440, height: 560, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-grid", width: 712, height: 600, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-short", width: 712, height: 860, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-short", width: 440, height: 1100, group: "home", tones: ["dark"], check: true, name: "home-short-440", optics: BAR },
  { fixture: "home-short-list-failed", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-still-in", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  // A desktop with no tray: Linea's own items under the account's, whole in the narrowest window too.
  { fixture: "home-menu", width: 712, height: 470, group: "home", tones: BOTH, check: false, optics: BAR, dom: [{ selector: "[data-menu-item]", count: 4 }, { selector: "[role=menuitemcheckbox][aria-checked=true]", count: 2 }] },
  { fixture: "home-menu-out", width: 360, height: 420, group: "home", tones: ["dark"], check: false, name: "home-menu-out-360", optics: BAR, dom: [{ selector: "[data-menu-item]", count: 4 }] },
  { fixture: "home-update", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-update", width: 360, height: 420, group: "home", tones: ["dark"], check: true, name: "home-update-360", optics: BAR },
  { fixture: "home-update-ready", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-still-in", width: 360, height: 420, group: "home", tones: ["dark"], check: true, name: "home-still-in-360", optics: BAR },
  { fixture: "home-list-failed", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-list-failed", width: 360, height: 420, group: "home", tones: ["dark"], check: true, name: "home-list-failed-360", optics: BAR },
  { fixture: "home-queue", width: 712, height: 470, group: "home", tones: BOTH, check: true, optics: BAR },
  { fixture: "home-failed", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-sheet", width: 712, height: 538, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-sheet-failed", width: 440, height: 560, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-sheet-company", width: 440, height: 560, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-consent", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-consent-sheet", width: 360, height: 538, group: "home", tones: ["dark"], check: true, optics: BAR },
  // Full, as an account's is: whole shelves and whole words at each size, with a song and without.
  { fixture: "home-full", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-full", width: 1000, height: 700, group: "home", tones: ["dark"], check: true, name: "home-full-1000", optics: BAR },
  { fixture: "home-full-song", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-full-song", width: 360, height: 600, group: "home", tones: ["dark"], check: true, name: "home-full-song-360", optics: BAR },
  { fixture: "home-full-update", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-full-song-update", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-full-update-ready", width: 420, height: 600, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-full-song-update-ready", width: 360, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-full-list-failed", width: 420, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-full-song-list-failed", width: 360, height: 600, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-full-still-in", width: 360, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-full-song-still-in", width: 1000, height: 700, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-words", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-words-song", width: 420, height: 640, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "home-loading", width: 712, height: 470, group: "home", tones: ["dark"], check: true, optics: BAR },
  { fixture: "onboarding-mark", width: 712, height: 470, group: "onboarding", tones: ["dark"], check: false, optics: NONE },
  { fixture: "onboarding-line", width: 712, height: 470, group: "onboarding", tones: ["dark"], check: false, optics: NONE },
  { fixture: "onboarding-opens", width: 712, height: 470, group: "onboarding", tones: ["dark"], check: false, optics: NONE },
  { fixture: "onboarding-two", width: 712, height: 470, group: "onboarding", tones: ["dark"], check: true, optics: BAR },
  { fixture: "onboarding-one", width: 332, height: 528, group: "onboarding", tones: ["dark"], check: true, optics: BAR_AND_BLOCK },
  { fixture: "onboarding-bar", width: 500, height: 70, group: "onboarding", tones: ["dark"], check: true, optics: NONE },
  { fixture: "onboarding-places", width: 712, height: 470, group: "onboarding", tones: ["dark"], check: true, optics: BAR },
  { fixture: "onboarding-places-one", width: 332, height: 528, group: "onboarding", tones: ["dark"], check: true, optics: BAR_AND_BLOCK },
  { fixture: "onboarding-places-store", width: 712, height: 470, group: "onboarding", tones: ["dark"], check: true, optics: BAR },
  { fixture: "onboarding-sheet", width: 712, height: 538, group: "onboarding", tones: ["dark"], check: true, optics: BAR },
  { fixture: "idle", width: 320, height: 252, group: "idle", tones: BOTH, check: true, optics: BAR },
  { fixture: "idle-extension", width: 320, height: 252, group: "idle", tones: BOTH, check: true, optics: BAR },
  { fixture: "idle-search", width: 320, height: 528, group: "idle", tones: BOTH, check: true, optics: BAR },
  { fixture: "idle-queue", width: 320, height: 528, group: "idle", tones: BOTH, check: true, optics: BAR },
  { fixture: "nolyrics", width: 320, height: 488, group: "nolyrics", tones: ALL, check: true, optics: BAR_AND_BLOCK },
  { fixture: "nolyrics-stalled", width: 320, height: 539, group: "nolyrics", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "nolyrics-retrying", width: 320, height: 539, group: "nolyrics", tones: BOTH, check: true, optics: BAR_AND_BLOCK, dom: RETRYING_ROW },
  { fixture: "nolyrics-nocover", width: 320, height: 488, group: "nolyrics", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "nolyrics-search", width: 320, height: 528, group: "nolyrics", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
  { fixture: "nolyrics-queue", width: 320, height: 528, group: "nolyrics", tones: BOTH, check: true, optics: BAR_AND_BLOCK },
];
