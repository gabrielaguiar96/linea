// What goes over what while the window goes from a form to another, read in the page itself at every frame of the way
// (home.e2e): the controls, the title, the artist and the progress, each where its ink is and only while it is seen. And the title, the artist and the bar's line over the cover, while it
// is as small as beside them: in one column they are over it.

/** Notes it from here on. */
export const NOTE_CROSSINGS = `(() => {
  const noted = window.__crossings = { frames: 0, seen: {}, met: {}, gone: [] };
  // The speaker is in every form: it is one and the same all the way.
  const speaker = document.querySelector(".row-end svg.speaker");
  const PIECES = {
    previous: ".transport [data-action=previous] svg", playPause: ".transport [data-action=playPause] svg", next: ".transport [data-action=next] svg",
    queue: ".row-end [data-player-tab=queue] svg", speaker: ".row-end svg.speaker", like: "[data-rate=like] svg", dislike: "[data-rate=dislike] svg",
    expand: ".expand svg", title: ".text:not(.text--detail)", artist: ".text--detail", progress: ".progress__track",
  };
  const opacity = (element) => { let all = 1; for (; element; element = element.parentElement) all *= Number(getComputedStyle(element).opacity); return all; };
  // The artist comes and goes by its colour.
  const ink = (element) => Number(/rgba\\(.*, ([\\d.]+)\\)/.exec(getComputedStyle(element).color)?.[1] ?? 1);
  const box = (name, element) => {
    if (name !== "title" && name !== "artist") return element.getBoundingClientRect();
    // A text's own length, cut by its room.
    const range = document.createRange(); range.selectNodeContents(element);
    const [text, room] = [range.getBoundingClientRect(), element.getBoundingClientRect()];
    return { left: Math.max(text.left, room.left), right: Math.min(text.right, room.right), top: Math.max(text.top, room.top), bottom: Math.min(text.bottom, room.bottom) };
  };
  const meets = (pair, deep) => { if (deep > 1) noted.met[pair] = Math.max(noted.met[pair] ?? 0, Math.round(deep * 10) / 10); };
  const step = () => {
    if (window.__crossings !== noted) return;
    const playing = document.querySelector(".playing");
    if (playing && document.querySelector("[data-form-moving]")) {
      noted.frames += 1;
      if (speaker && !speaker.isConnected && noted.gone.length === 0) noted.gone.push("speaker");
      const seen = Object.entries(PIECES).flatMap(([name, at]) => { const element = playing.querySelector(at); return element && opacity(element) * ink(element) > 0.05 ? [[name, box(name, element)]] : []; });
      for (const [name] of seen) noted.seen[name] = (noted.seen[name] ?? 0) + 1;
      seen.forEach(([a, one], i) => { for (const [b, other] of seen.slice(i + 1)) {
        const deep = Math.min(Math.min(one.right, other.right) - Math.max(one.left, other.left), Math.min(one.bottom, other.bottom) - Math.max(one.top, other.top));
        meets(a + " over " + b, deep);
      } });
      const cover = playing.querySelector(".cover")?.getBoundingClientRect();
      if (cover && cover.width < 160) for (const [name, one] of seen) {
        if (name === "title" || name === "artist") meets(name + " over the cover", Math.min(cover.right - one.left, one.right - cover.left, cover.bottom - one.top, one.bottom - cover.top));
      }
      // Its own ways off it and onto it are with the window taller.
      const line = playing.querySelector(".bar-line");
      if (cover && line && playing.getBoundingClientRect().height < 105) { noted.seen.line = (noted.seen.line ?? 0) + 1; meets("line over the cover", cover.right - line.getBoundingClientRect().left); }
    }
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
  return "";
})()`;
/** What was noted: how many frames of a way, in how many each piece was seen, how deep, in px, one went over another, and what
 *  left the page instead of only not being seen. */
export type Crossings = { frames: number; seen: Record<string, number>; met: Record<string, number>; gone: string[] };
export const CROSSINGS = "(() => { const noted = window.__crossings; delete window.__crossings; return JSON.stringify(noted); })()";
