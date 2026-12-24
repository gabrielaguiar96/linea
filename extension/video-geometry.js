// Origem: lyric-overlay-plus 88cc64d6:browser-extension/video-geometry.js
// Where the page's video is: raw numbers, in CSS pixels. What they come to on the screen is the app's to say.
(() => {
  const linea = (globalThis.__linea ??= {});

  const GEOMETRY_PROBE_INTERVAL_MS = 100;
  const GEOMETRY_BURST_FRAME_COUNT = 8;

  /** The page's video: the biggest one, whatever its size (YouTube Music's has none while the song's art shows). */
  function pickVideo() {
    const area = (video) => {
      const { width, height } = video.getBoundingClientRect();
      return width * height;
    };
    return [...document.querySelectorAll("video")].reduce((best, video) => (best === null || area(video) > area(best) ? video : best), null);
  }

  function readControlsVisible() {
    const player = document.querySelector(".html5-video-player");
    return player !== null && !player.classList.contains("ytp-autohide");
  }

  /** `null` for a video that is not drawn. */
  function readGeometry(video) {
    const { x, y, width, height } = video.getBoundingClientRect();
    if (width <= 0 || height <= 0) return null;
    return {
      screenX: window.screenX,
      screenY: window.screenY,
      outerWidth: window.outerWidth,
      outerHeight: window.outerHeight,
      innerWidth: window.innerWidth,
      innerHeight: window.innerHeight,
      devicePixelRatio: window.devicePixelRatio,
      video: { x, y, width, height },
      controlsVisible: readControlsVisible(),
      fullscreen: document.fullscreenElement !== null,
    };
  }

  linea.videoGeometry = { GEOMETRY_PROBE_INTERVAL_MS, GEOMETRY_BURST_FRAME_COUNT, pickVideo, readGeometry };
})();
