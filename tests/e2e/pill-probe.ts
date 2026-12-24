// The pill over the lyrics, measured in the page, for both surfaces (the regular window's
// `PlayingTwoCol` and the YouTube mode's `PlayerLyrics`): its text and box, the lines' scroller's
// box and whether it clips, and whether any line's visible part is under the pill.
export const PILL_PROBE = `(() => {
  const pill = document.querySelector('[data-sync-status]');
  const scroller = document.querySelector('[data-lyrics-scroller]');
  if (!scroller) return JSON.stringify(null);
  const s = scroller.getBoundingClientRect();
  // Where it draws from: under the pill's band while the pill is in it (data-edge).
  const top = s.top + Number(scroller.dataset.edge ?? 0);
  const box = scroller.parentElement.getBoundingClientRect();
  const p = pill ? pill.getBoundingClientRect() : null;
  const visible = [...scroller.querySelectorAll('[data-line]')].map((l) => l.getBoundingClientRect()).filter((r) => r.bottom > top && r.top < s.bottom && r.height > 0);
  return JSON.stringify({
    text: pill ? pill.textContent.trim() : null,
    pillTop: p ? Math.round(p.top - box.top) : null,
    pillBottom: p ? Math.round(p.bottom - box.top) : null,
    scrollerTop: Math.round(top - box.top),
    linesTop: Math.round(scroller.querySelector('[data-line]')?.getBoundingClientRect().top - box.top),
    clips: ['auto', 'scroll', 'hidden'].includes(getComputedStyle(scroller).overflowY),
    lines: visible.length,
    covered: p === null ? 0 : visible.filter((r) => Math.max(r.top, top) < p.bottom - 0.5 && r.right > p.left && r.left < p.right).length,
  });
})()`;

/**
 * The pill's text as the page shows it (`null`: no pill), as JSON. Read from the element and not from
 * the HTML: the pill draws a ring or a check before its text, where a regex over the markup would stop.
 */
export const PILL_TEXT = "JSON.stringify(document.querySelector('[data-sync-status]')?.textContent.trim() ?? null)";

/**
 * The pill's text and whole sentence, read from the one element in one eval (`null`: no pill), as JSON: its
 * `aria-label` (`null`: one whose text says it all), which a running sync's pill fills with its step
 * ("Syncing to the audio · listening"), its short text being only "Syncing". One read, so a label is always
 * judged with the text drawn beside it, never one of the next step's pill.
 */
export const PILL_READ =
  "JSON.stringify(((pill) => (pill ? { text: pill.textContent.trim(), label: pill.getAttribute('aria-label') } : null))(document.querySelector('[data-sync-status]')))";

/** What `PILL_READ` reads. */
export type PillRead = { text: string; label: string | null } | null;

export interface Pill {
  text: string | null;
  pillTop: number | null;
  pillBottom: number | null;
  /** Where the lines are drawn from. */
  scrollerTop: number;
  /** Where the first line is, scrolled out or not: with the clock stopped, every line's place moves with it. */
  linesTop: number;
  clips: boolean;
  lines: number;
  covered: number;
}

/** A pill shown where no line is ever under it: the scroller, which clips the lines, draws from below it. */
export function clear(pill: Pill): boolean {
  return pill.text !== null && pill.pillBottom !== null && pill.clips && pill.lines > 0 && pill.scrollerTop >= pill.pillBottom && pill.covered === 0;
}
