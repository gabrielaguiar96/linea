// What the window's page would keep in memory for good, read in the page itself (ytmusic.e2e). WebKit keeps every animation
// that script made or was given, with its element and what its `onfinish` reaches, until both go; and a font, and the style of all that inherits a
// custom property, for every value it is given. None of it shows on the screen: only the memory grows.
import { readFileSync, readdirSync } from "node:fs";

/** Notes, from here on, every animation the page's script makes or is given, and whose it is. */
export const NOTE_ANIMATIONS = `(() => {
  const noted = window.__noted = [];
  const note = (animation, element) => (noted.push([animation, element]), animation);
  const { animate, getAnimations } = Element.prototype;
  Element.prototype.animate = function (...asked) { return note(animate.apply(this, asked), this); };
  Element.prototype.getAnimations = function (...asked) { return getAnimations.apply(this, asked).map((one) => note(one, one.effect?.target ?? null)); };
  window.__noteNoMore = () => { Object.assign(Element.prototype, { animate, getAnimations }); delete window.__noted; delete window.__noteNoMore; };
  return "on";
})()`;
/** Of those: how many are of an element that has left the page, and which of these still hold it. Svelte ends its own once more
 *  as the element goes, and leaves a function that does nothing in the place of who waited: that one reaches nothing. */
export const LEFT_BEHIND = `JSON.stringify((() => {
  const gone = window.__noted.filter(([, element]) => element && !element.isConnected);
  return { gone: gone.length, holding: gone.filter(([animation]) => animation.effect !== null || !/^(null|\\(\\)\\s*=>\\s*\\{\\s*\\})$/.test(String(animation.onfinish))).map(([, element]) => element.className) };
})())`;

/** Notes, from here on, the values each piece is given inline: its font's weight and size, and the custom properties of what
 *  has others inside. */
export const NOTE_VALUES = `(() => {
  const given = window.__given = {};
  const look = (element) => {
    const say = (name, value) => value && ((given[element.classList[0] + " " + name] ??= {})[value] = 1);
    for (const name of ["font-weight", "font-size"]) say(name, element.style.getPropertyValue(name));
    if (element.firstElementChild) for (const name of element.style) if (name.startsWith("--")) say(name, element.style.getPropertyValue(name));
  };
  const watch = window.__values = new MutationObserver((seen) => { for (const { target } of seen) if (target.style) look(target); });
  watch.observe(document.body, { subtree: true, attributes: true, attributeFilter: ["style"] });
  return "on";
})()`;
/** How many values each was given, the most first; and no more are noted. */
export const GIVEN = `JSON.stringify((() => {
  window.__values.disconnect();
  return Object.entries(window.__given).map(([what, values]) => [what, Object.keys(values).length]).sort((a, b) => b[1] - a[1]);
})())`;

/** The memory of the process that draws the window, in MB: the first of WebKit's under the app (Linux). */
export function screenMemory(app = Number(process.env.LINEA_APP_PID)): number {
  const all = readdirSync("/proc").flatMap((entry) => {
    try {
      const stat = readFileSync(`/proc/${Number(entry)}/stat`, "utf8"); // "pid (comm) state ppid ... starttime"
      const rest = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
      return [{ pid: Number(entry), name: stat.slice(stat.indexOf("(") + 1, stat.lastIndexOf(")")), parent: Number(rest[1]), born: Number(rest[19]) }];
    } catch {
      return []; // No process, or one that ended while being read.
    }
  });
  const under = (pid: number): boolean => pid === app || (pid > 1 && under(all.find((one) => one.pid === pid)?.parent ?? 0));
  const [screen] = all.filter((one) => one.name.startsWith("WebKitWebProces") && under(one.pid)).sort((a, b) => a.born - b.born || a.pid - b.pid);
  if (!screen) throw new Error("no process draws the window");
  return Number(/^Pss:\s+(\d+)/m.exec(readFileSync(`/proc/${screen.pid}/smaps_rollup`, "utf8"))![1]) / 1024;
}
