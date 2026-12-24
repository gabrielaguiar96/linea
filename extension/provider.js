// Origem: lyric-overlay-plus 88cc64d6:browser-extension/provider.js
// Which of YouTube's sites this is, and which video its address names.
(() => {
  const linea = (globalThis.__linea ??= {});

  function detectProvider(url) {
    const { hostname } = new URL(url);
    if (hostname === "music.youtube.com") return "youtube-music";
    return hostname === "www.youtube.com" ? "youtube" : null;
  }

  /** The video a page is about. YouTube Music goes on playing on its other pages, whose address names none. */
  function videoIdOf(url) {
    const { pathname, searchParams } = new URL(url);
    if (pathname === "/watch") return searchParams.get("v");
    return /^\/shorts\/([^/]+)/.exec(pathname)?.[1] ?? null;
  }

  linea.provider = { detectProvider, videoIdOf };
})();
