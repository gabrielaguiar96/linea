// Origem: lyric-overlay-plus 88cc64d6:browser-extension/bridge-reporting.js
// The report the app gets of this tab, and when it goes. It carries no address, no picture and nothing of the account.
(() => {
  const linea = (globalThis.__linea ??= {});

  const REPORT_INTERVAL_MS = 500;
  /** A worker that died with a report in its hands never answers: the next one goes anyway. */
  const LOST_AFTER_MS = 3_000;

  /** The page's video, and which one it is; `null`: nothing here plays a video. */
  function onPage() {
    const provider = linea.provider.detectProvider(location.href);
    // On YouTube a video with no page of its own is a preview, or the corner's.
    const videoId = provider && (linea.provider.videoIdOf(location.href) ?? (provider === "youtube-music" ? linea.player.playingId() : null));
    const video = videoId && linea.videoGeometry.pickVideo();
    return video ? { provider, videoId, video } : null;
  }

  /** `null`: nothing here plays a video. `placed`: with where the video is. */
  function makeReport({ hideCaptionsPref, placed = true }) {
    const found = onPage();
    if (!found) return null;
    const { provider, videoId, video } = found;
    const details = linea.player.detailsOf(videoId);
    const session = navigator.mediaSession?.metadata;
    const mediaMs = video.duration * 1000;
    const ad = linea.player.isAd(videoId, mediaMs);
    return {
      v: 1,
      provider,
      videoId,
      // As the browser tells them to the system, letter by letter: it is by them that the app knows this tab.
      sessionTitle: session?.title ?? null,
      sessionArtist: session?.artist ?? null,
      videoTitle: details?.title ?? null,
      videoArtist: details?.artist ?? null,
      // The media's own length is exact, and an ad's in an ad; a live one's has no end.
      durationMs: ad ? (details?.durationMs ?? null) : Number.isFinite(mediaMs) ? Math.round(mediaMs) : null,
      positionMs: Math.round(video.currentTime * 1000),
      positionAtMs: Date.now(),
      ratePermille: Math.round(video.playbackRate * 1000) || null,
      playing: !video.paused && !video.ended,
      ad,
      pageVisible: document.visibilityState === "visible",
      windowFocused: document.hasFocus(),
      hideCaptionsPref,
      geometry: placed ? linea.videoGeometry.readGeometry(video) : null,
    };
  }

  /** The last word on a video whose page goes. */
  const farewellOf = (report) => ({ ...report, positionAtMs: Date.now(), pageVisible: false, windowFocused: false, geometry: null, left: true });

  /** One report at a time; what is asked for meanwhile is one more after it. */
  function makeScheduler(send) {
    let [sending, again] = [false, false];
    return async function schedule() {
      if (sending) {
        again = true;
        return;
      }
      sending = true;
      do {
        again = false;
        let lost;
        await Promise.race([send(), new Promise((resolve) => (lost = setTimeout(resolve, LOST_AFTER_MS)))]).catch(() => {});
        clearTimeout(lost);
      } while (again);
      sending = false;
    };
  }

  /** Reports at each frame for a while: a window on the move says so late, and in steps. */
  function makeGeometryBurstScheduler(schedule) {
    let [frames, asked] = [0, false];
    const next = () => {
      if (asked || frames <= 0) return;
      asked = true;
      requestAnimationFrame(() => {
        asked = false;
        frames -= 1;
        schedule();
        next();
      });
    };
    return () => {
      schedule();
      frames = linea.videoGeometry.GEOMETRY_BURST_FRAME_COUNT;
      next();
    };
  }

  /** Nothing tells a page that its window moved, nor that an ad took the video's place: they are looked at. */
  function makeChangeDetector(read, onChange) {
    let last = null;
    return () => {
      const now = read();
      if (now === last) return;
      const first = last === null;
      last = now;
      if (!first) onChange();
    };
  }

  function readPlace() {
    const found = onPage();
    const geometry = found && linea.videoGeometry.readGeometry(found.video);
    // The pointer moves and the page does not.
    return geometry && JSON.stringify({ ...geometry, pointer: geometry.pointer !== null });
  }

  /** What plays, by the names the system is told at this same moment. */
  function readTrack() {
    const report = makeReport({ placed: false });
    return report && JSON.stringify([report.videoId, report.ad, report.playing, report.sessionTitle, report.sessionArtist]);
  }

  linea.report = { REPORT_INTERVAL_MS, LOST_AFTER_MS, makeReport, farewellOf, makeScheduler, makeGeometryBurstScheduler, makeChangeDetector, readPlace, readTrack };
})();
