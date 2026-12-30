// What goes over what while the window goes from a form to another, read in the page itself at every frame of the way
// (home.e2e): the controls, the title, the artist and the progress, each where its ink is and only while it is seen.

/** Notes it from here on. */
export const NOTE_CROSSINGS = `(() => {
  const noted = window.__crossings = { frames: 0, seen: {}, met: {}, gone: [], faded: [] };
  // The speaker is in every form, and the lyrics' button in the clip's two: each is one and the same all the way between them.
  const kept = Object.entries({ speaker: ".row-end svg.speaker", lyricsOnVideo: ".row-end [data-action=lyricsOnVideo]" }).flatMap(([name, at]) => { const element = document.querySelector(at); return element ? [[name, element]] : []; });
  const PIECES = {
    previous: ".transport [data-action=previous] svg", playPause: ".transport [data-action=playPause] svg", next: ".transport [data-action=next] svg",
    queue: ".row-end [data-player-tab=queue] svg", lyricsOnVideo: ".row-end [data-action=lyricsOnVideo] svg", speaker: ".row-end svg.speaker", like: "[data-rate=like] svg", dislike: "[data-rate=dislike] svg",
    expand: ".expand svg", title: ".text:not(.text--detail)", artist: ".text--detail", progress: ".progress__track",
    musicOrVideo: ".chrome .views",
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
  const step = () => {
    if (window.__crossings !== noted) return;
    const playing = document.querySelector(".playing");
    if (playing && document.querySelector("[data-form-moving]")) {
      noted.frames += 1;
      for (const [name, element] of kept) if (!element.isConnected && !noted.gone.includes(name)) noted.gone.push(name);
      const seen = Object.entries(PIECES).flatMap(([name, at]) => { const element = playing.querySelector(at); return element && opacity(element) * ink(element) > 0.05 ? [[name, box(name, element)]] : []; });
      const views = playing.querySelector(PIECES.musicOrVideo);
      if (views && opacity(views) > 0.01 && opacity(views) < 0.99 && noted.faded.length === 0) noted.faded.push("musicOrVideo");
      for (const [name] of seen) noted.seen[name] = (noted.seen[name] ?? 0) + 1;
      seen.forEach(([a, one], i) => { for (const [b, other] of seen.slice(i + 1)) {
        const deep = Math.min(Math.min(one.right, other.right) - Math.max(one.left, other.left), Math.min(one.bottom, other.bottom) - Math.max(one.top, other.top));
        if (deep > 1) noted.met[a + " over " + b] = Math.max(noted.met[a + " over " + b] ?? 0, Math.round(deep * 10) / 10);
      } });
    }
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
  return "";
})()`;
/** What was noted: how many frames of a way, in how many each piece was seen, how deep, in px, one went over another, what
 *  left the page instead of only not being seen, and what was seen on its way in or out, and not cut. */
export type Crossings = { frames: number; seen: Record<string, number>; met: Record<string, number>; gone: string[]; faded: string[] };
export const CROSSINGS = "(() => { const noted = window.__crossings; delete window.__crossings; return JSON.stringify(noted); })()";
