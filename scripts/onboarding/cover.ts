// The cover of the demonstration's song, drawn here and nobody else's: a sun going down over a sea of lines, as lyrics are.
// `src/onboarding/cover.jpg` is this at 1000 px (`bun scripts/onboarding/cover.ts > cover.svg`, opened and saved by any browser): the
// window's background reads a picture's colours and blurs it, which a drawing makes slow.
const LINES = 17;

/** One of the sea's lines: longer waves and higher ones the nearer it is. */
function wave(nth: number): string {
  const y = 196 + nth * nth * 0.62 + nth * 3.4;
  const lift = 1.6 + nth * 0.5;
  let path = "";
  for (let x = -10; x <= 410; x += 10) {
    const underTheSun = Math.exp(-(((x - 200) / (110 + nth * 14)) ** 2));
    const at = y + Math.sin(x / (30 + nth * 3.2) + nth * 0.55) * lift * underTheSun + Math.sin(x / (78 + nth * 5) - nth * 0.3) * lift * 0.6;
    path += `${path === "" ? "M" : "L"}${x} ${at.toFixed(1)}`;
  }
  return `<path d="${path}" fill="none" stroke="${nth < 7 ? "#ffe7cf" : "#ffd2dc"}" stroke-opacity="${(0.95 - nth * 0.035).toFixed(2)}" stroke-width="${(1 + nth * 0.13).toFixed(2)}"/>`;
}

export const coverSvg = (): string => `<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="1000" viewBox="0 0 400 400"><defs>
<linearGradient id="sky" x2=".22" y2="1"><stop stop-color="#3b2a8f"/><stop offset=".62" stop-color="#c23b78"/><stop offset="1" stop-color="#f0744a"/></linearGradient>
<linearGradient id="sea" x2=".18" y2="1"><stop stop-color="#8a2a72"/><stop offset=".3" stop-color="#5a1d66"/><stop offset="1" stop-color="#1b1147"/></linearGradient>
<radialGradient id="glow"><stop stop-color="#ff9a5a" stop-opacity=".7"/><stop offset="1" stop-color="#ff5f6c" stop-opacity="0"/></radialGradient>
<linearGradient id="sun" x2="0" y2="1"><stop stop-color="#ffdf9e"/><stop offset="1" stop-color="#ff6a5c"/></linearGradient>
<clipPath id="over"><path d="M0 0h400v199H0z"/></clipPath></defs>
<path fill="url(#sky)" d="M0 0h400v200H0z"/><path fill="url(#sea)" d="M0 196h400v204H0z"/><circle cx="200" cy="186" r="170" fill="url(#glow)"/><circle cx="200" cy="168" r="66" fill="url(#sun)" clip-path="url(#over)"/>
${Array.from({ length: LINES }, (_, nth) => wave(nth)).join("\n")}
</svg>`;

if (import.meta.main) console.log(coverSvg());
