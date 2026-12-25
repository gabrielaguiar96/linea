// The queue opens at the song that plays, with the ones already played above it, a scroll away, and goes
// with the music from there. Once the person scrolls somewhere else the list is theirs: it stays where they
// left it, until they come back to that place or open the queue again.
import { LIST } from "../lib/look";

/** How far under the list's top the "Now playing" section starts: its heading's text right where the top fade ends. */
export const NOW_UNDER = LIST.fadePx - LIST.sectionPadTop;

/**
 * Where the scroller stands with "Now playing" at its top, the played rows gone above it. A list that ends
 * before that stands at its end.
 */
export function nowScrollTop(nowTop: number, clientHeight: number, scrollHeight: number): number {
  return Math.max(0, Math.min(nowTop - NOW_UNDER, scrollHeight - clientHeight));
}

/** What `follower` reads and writes of the queue's scroller (an element, or a stand-in in a test). */
export type Followed = {
  scrollTop: number;
  readonly clientHeight: number;
  readonly scrollHeight: number;
  /** The top of the "Now playing" section in the content; `null` with none. */
  readonly nowTop: number | null;
};

/** Where the person left the queue, kept by who opens it; `null`, it goes with the music. */
export type Kept = { queueAt: number | null };

/** `place` after anything that moves the rows or the room; `scrolled` on every scroll, the person's and its own. */
export function follower(list: Followed, kept: Kept = { queueAt: null }): { place(): void; scrolled(): void } {
  let following = kept.queueAt === null;
  if (kept.queueAt !== null) list.scrollTop = kept.queueAt;
  /** Where this one left the list; `null` before the first time. */
  let left: number | null = null;
  const target = () => (list.nowTop === null ? null : nowScrollTop(list.nowTop, list.clientHeight, list.scrollHeight));
  return {
    place() {
      const top = target();
      if (top === null) return;
      // Rows or pictures may come between the person's scroll and its event: the list is theirs already. One that got
      // shorter only stands at its new end.
      const end = list.scrollHeight - list.clientHeight;
      const moved = left !== null && Math.abs(list.scrollTop - Math.min(left, end)) > 1;
      if (moved) following = Math.abs(list.scrollTop - top) <= 1;
      kept.queueAt = following ? null : list.scrollTop;
      if (!following) return;
      list.scrollTop = top;
      left = list.scrollTop;
    },
    scrolled() {
      const top = target();
      // A pixel of slack: a scroll position is kept to the device's pixels.
      if (top === null) return;
      following = Math.abs(list.scrollTop - top) <= 1;
      left = following ? list.scrollTop : null;
      kept.queueAt = following ? null : list.scrollTop;
    },
  };
}

/** A Svelte action on the queue's scroller, which is the offset parent of its sections. */
export function queueFollow(node: HTMLElement, kept?: Kept): { destroy(): void } {
  const { place, scrolled } = follower({
    get scrollTop() {
      return node.scrollTop;
    },
    set scrollTop(top: number) {
      node.scrollTop = top;
    },
    get clientHeight() {
      return node.clientHeight;
    },
    get scrollHeight() {
      return node.scrollHeight;
    },
    get nowTop() {
      return node.querySelector<HTMLElement>("[data-queue-section=now]")?.offsetTop ?? null;
    },
  }, kept);
  // Only this one moves the list for rows that come and go above the song, not the webview too.
  node.style.setProperty("overflow-anchor", "none");
  const resize = new ResizeObserver(place);
  resize.observe(node);
  // The rows changed: before the next paint, so no frame shows the list on its way.
  const rows = new MutationObserver(place);
  rows.observe(node, { childList: true, subtree: true });
  node.addEventListener("scroll", scrolled, { passive: true });
  place();
  return {
    destroy() {
      resize.disconnect();
      rows.disconnect();
      node.removeEventListener("scroll", scrolled);
    },
  };
}
