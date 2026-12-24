// Origem: lyric-overlay-plus 88cc64d6:browser-extension/page-media-state.js
// In the page's own world, for the one thing the other world cannot read: what the page's player says of its video. It
// changes nothing of the page and takes no order.
(() => {
  // Injected again (the extension was updated): the newest stays.
  window.__lineaPageState?.stop();

  /** The player's, not `ytInitialPlayerResponse`: that one stays at the first video of the page. */
  function readVideoDetails() {
    const details = document.getElementById("movie_player")?.getPlayerResponse?.()?.videoDetails;
    if (!details) return null;
    return { videoId: details.videoId, title: details.title, author: details.author, lengthSeconds: Number(details.lengthSeconds) };
  }

  const EVERY_MS = 100;
  const tell = () => window.postMessage({ type: "LINEA_VIDEO_DETAILS", details: readVideoDetails() }, location.origin);
  const interval = setInterval(tell, EVERY_MS);
  tell();
  window.__lineaPageState = { stop: () => clearInterval(interval) };
})();
