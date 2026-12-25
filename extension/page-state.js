// Origem: lyric-overlay-plus 88cc64d6:browser-extension/page-media-state.js
// In the page's own world, for the one thing the other world cannot read: what the page's player says of its video. It
// changes nothing of the page. It looks only while it is asked to (`lifecycle.js`), so that it stops by itself when the
// extension is gone, and it speaks when it is asked and when what it sees changes.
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
  /** Three times what goes between two questions. */
  const UNASKED_MS = 3_000;
  let [interval, askedAt, told] = [null, 0, null];

  function look() {
    if (Date.now() - askedAt > UNASKED_MS) return rest();
    const details = readVideoDetails();
    const now = JSON.stringify(details);
    if (now === told) return;
    told = now;
    window.postMessage({ type: "LINEA_VIDEO_DETAILS", details }, location.origin);
  }
  function rest() {
    clearInterval(interval);
    interval = null;
  }
  /** Who asks may have just come, and heard nothing yet. */
  function asked() {
    [askedAt, told] = [Date.now(), null];
    interval ??= setInterval(look, EVERY_MS);
    look();
  }
  function stop() {
    rest();
    window.removeEventListener("message", heard);
  }
  /** The person took the consent back (`lifecycle.js`): this world has no other way to know. */
  function heard({ source, data }) {
    if (source !== window) return;
    if (data?.type === "LINEA_ASK") asked();
    if (data?.type === "LINEA_LEAVE") stop();
  }
  window.addEventListener("message", heard);
  window.__lineaPageState = { stop };
  // The question may have come before this script did.
  asked();
})();
