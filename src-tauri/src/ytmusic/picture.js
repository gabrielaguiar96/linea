// How good the clip's picture is: when to ask the player for a better one. Pure, as song.js: page.js reads the player and
// does what comes back in `range`.
//
// YouTube chooses the picture by the size the page has as the song is loaded, and hardly changes it afterwards: a page that
// grew from 240 × 135 to 1228 × 691 played on in 360p, of a clip that had 1080p. Asked for a better one it comes from the
// next piece on, with what is there already played to its end and no stop (all measured, on the real page):
//   setPlaybackQualityRange("tiny", best)   the least stays low, so that a slow network never stops the song
//   setPlaybackQualityRange("auto", "auto") once the player fetches it, or after a while: it goes on with it by itself. In
//                                           the same moment as the first it undoes it
// One ask as the page grows, once its size is at rest; never for less, and never over an ad.
//
//   picture(was, see, at) -> { ...next, range: null | [least, most] }
//   see: { load, px, plays, ad, fetched, best() }: the song's load, the page's pixels, whether its clip plays and is to be
//   seen, what the player fetches now, and the best for this size.
const LINES = { tiny: 144, small: 240, medium: 360, large: 480, hd720: 720, hd1080: 1080, hd1440: 1440, hd2160: 2160, highres: 4320 };
const AT_REST_MS = 1_000;
const ASKED_MS = 8_000;
const AUTO = ["auto", "auto"];

/** The best for the page's size, of the player's own "what plays / what would be best" ("640x360@24 / 1920x1080@24"): by
 *  the lines of the 16:9 it goes in, as YouTube names one that is wider or taller. */
const bestOf = (resolution) => {
  const [, width, height] = /\/\s*(\d+)x(\d+)/.exec(resolution ?? "") ?? [];
  const lines = Math.max(Math.min(width, height), (Math.max(width, height) * 9) / 16);
  return Object.keys(LINES).find((name) => LINES[name] * 1.05 >= lines) ?? null;
};

const picture = (was, see, at) => {
  const { load, px } = see;
  // Loaded at this size, and YouTube chose by it.
  if (was?.load !== load) return { load, px, now: px, since: at, asked: null, range: was?.asked ? AUTO : null };
  const next = { ...was, range: null };
  if (px !== was.now) Object.assign(next, { now: px, since: at });
  if (was.asked) {
    if (!see.ad && LINES[see.fetched] < LINES[was.asked.best] && at - was.asked.at < ASKED_MS) return next;
    // Cut off by an ad, it is still to be asked for.
    return { ...next, px: see.ad ? was.px : was.asked.px, asked: null, range: AUTO };
  }
  if (px === was.px || px !== was.now || at - was.since < AT_REST_MS) return next;
  if (px < was.px) return { ...next, px };
  if (!see.plays) return next;
  const best = see.best();
  if (!(best in LINES) || !(see.fetched in LINES)) return next; // the player does not say
  if (LINES[best] <= LINES[see.fetched]) return { ...next, px };
  return { ...next, asked: { best, px, at }, range: ["tiny", best] };
};
