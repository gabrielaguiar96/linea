// Origem: lyric-overlay-plus 88cc64d6:browser-extension/youtube-metadata.js
// What the page's player says of its video, and whether an ad is in its place.
(() => {
  const linea = (globalThis.__linea ??= {});
  let latest = null;

  const text = (value) => (typeof value === "string" && value.trim() ? value : null);

  function handlePageMessage(event) {
    if (event.source !== window || event.data?.type !== "LINEA_VIDEO_DETAILS") return;
    const details = event.data.details;
    latest = text(details?.videoId) && {
      videoId: details.videoId,
      title: text(details.title),
      artist: text(details.author),
      // A live one has 0.
      durationMs: details.lengthSeconds > 0 ? Math.round(details.lengthSeconds * 1000) : null,
    };
  }

  /** The player's word on `videoId`: while it goes to another video, it may still be on the last one. */
  const detailsOf = (videoId) => (latest?.videoId === videoId ? latest : null);
  /** The video the player is on, for a page whose address names none. */
  const playingId = () => latest?.videoId ?? null;

  function isAdShowing() {
    if (document.querySelector(".html5-video-player.ad-showing,.html5-video-player.ad-interrupting")) return true;
    // YouTube keeps hidden ad UI after SPA navigation; its presence is not a live ad.
    return [...document.querySelectorAll(".ytp-ad-player-overlay,.ytp-ad-module,.ytp-ad-text")].some((indicator) =>
      indicator.checkVisibility({ contentVisibilityAuto: true, opacityProperty: true, visibilityProperty: true }),
    );
  }

  /** The player tells a video's length in whole seconds: closer than this, the media is the video. */
  const SAME_LENGTH_MS = 2_000;

  /** Whether what plays in the place of `videoId` is an ad, by its length too: the player may leave its mark of an ad
   *  behind when the ad is over, and an ad may be as long as the video, or longer. */
  function isAd(videoId, mediaMs) {
    const videoMs = detailsOf(videoId)?.durationMs;
    if (!videoMs || !(mediaMs > 0)) return isAdShowing();
    if (videoMs - mediaMs >= 10_000 && mediaMs < videoMs * 0.75) return true;
    return Math.abs(videoMs - mediaMs) >= SAME_LENGTH_MS && isAdShowing();
  }

  linea.player = { handlePageMessage, detailsOf, playingId, isAdShowing, isAd };
})();
