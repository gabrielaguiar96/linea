// What runs in YouTube's pages. Not in the manifest, whose scripts run before anybody is asked: `background.js` puts these
// there once the person agrees (`consent.js`), and takes them out.
(() => {
  const linea = (globalThis.__linea ??= {});
  const YOUTUBE = ["https://www.youtube.com/*", "https://music.youtube.com/*"];

  linea.contentScripts = [
    { id: "page-state", matches: YOUTUBE, js: ["page-state.js"], runAt: "document_start", world: "MAIN" },
    {
      id: "report",
      matches: YOUTUBE,
      js: ["consent.js", "provider.js", "player.js", "video-geometry.js", "report.js", "captions-hide.js", "lifecycle.js"],
      runAt: "document_start",
      world: "ISOLATED",
    },
  ];
})();
