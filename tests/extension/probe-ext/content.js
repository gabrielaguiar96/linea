// The gate's probe: raw numbers, by the same road as the extension's (content script, service worker, local fetch).
(() => {
  let page = null;
  window.addEventListener("message", (event) => {
    if (event.source === window && event.data?.lineaProbe) page = event.data.lineaProbe;
  });
  const report = () => {
    const videos = [...document.querySelectorAll("video")].map((video) => ({ video, rect: video.getBoundingClientRect() }));
    const { video, rect } = videos.sort((a, b) => b.rect.width * b.rect.height - a.rect.width * a.rect.height)[0] ?? {};
    const metadata = navigator.mediaSession?.metadata;
    const classes = document.getElementById("movie_player")?.classList;
    return {
      kind: "report",
      path: location.pathname + location.search,
      atMs: Date.now(),
      loadedAtMs: Math.round(performance.timeOrigin),
      // As this world sees the same object: is the page's own world needed for it?
      session: metadata ? { title: metadata.title, artist: metadata.artist } : null,
      page,
      ad: classes ? classes.contains("ad-showing") || classes.contains("ad-interrupting") : null,
      video: video ? { positionMs: video.currentTime * 1000, durationMs: Number.isFinite(video.duration) ? video.duration * 1000 : null, playing: !video.paused && !video.ended, rate: video.playbackRate } : null,
      focused: document.hasFocus(),
      visible: document.visibilityState === "visible",
      fullscreen: document.fullscreenElement !== null,
      geometry: {
        screenX: window.screenX, screenY: window.screenY,
        outerWidth: window.outerWidth, outerHeight: window.outerHeight,
        innerWidth: window.innerWidth, innerHeight: window.innerHeight,
        devicePixelRatio: window.devicePixelRatio,
        video: rect ? { x: rect.x, y: rect.y, width: rect.width, height: rect.height } : null,
      },
    };
  };
  let sending = false;
  setInterval(async () => {
    if (sending) return;
    sending = true;
    try {
      await chrome.runtime.sendMessage(report());
    } catch {
      // The worker was asleep and is on its way: the next one.
    } finally {
      sending = false;
    }
  }, 100);
})();
