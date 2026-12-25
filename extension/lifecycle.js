// Origem: lyric-overlay-plus 88cc64d6:browser-extension/lifecycle.js
// The reports of this page, from its first moment to its last.
(() => {
  const linea = (globalThis.__linea ??= {});
  // Injected again (the extension was updated): the old one cannot reach the extension any more, and gives its place.
  linea.leave?.();

  /** The page's world looks at its player while it is asked to (`page-state.js`). */
  const ASK_INTERVAL_MS = 1_000;
  const ask = () => window.postMessage({ type: "LINEA_ASK" }, location.origin);

  const intervals = new Set();
  const listeners = [];
  let hideCaptionsPref = true;
  let left = false;
  /** What the app was told last of a video that is still the page's. */
  let last = null;

  const every = (ms, run) => intervals.add(setInterval(run, ms));
  const on = (target, type, run, capture = false) => {
    target.addEventListener(type, run, capture);
    listeners.push([target, type, run, capture]);
  };

  async function send() {
    // The extension was updated or removed, and this page's script left behind.
    if (!chrome.runtime?.id) return leave();
    const report = linea.report.makeReport({ hideCaptionsPref });
    if (!report) {
      linea.captions.hideCaptions(false);
      return parted();
    }
    last = report;
    const reply = await chrome.runtime.sendMessage({ type: "LINEA_REPORT", report }).catch(() => null);
    // Stopped meanwhile: the captions are back, and stay.
    if (intervals.size > 0) linea.captions.hideCaptions(reply?.hideCaptions === true);
  }

  /** YouTube goes from a video to a page with none without loading another: no `pagehide` says so. One whose address still
   *  names the video only has no player for a moment. */
  function parted() {
    if (last === null || linea.provider.videoIdOf(location.href) === last.videoId) return;
    const report = linea.report.farewellOf(last);
    last = null;
    return chrome.runtime.sendMessage({ type: "LINEA_REPORT", report }).catch(() => null);
  }

  function start() {
    if (intervals.size > 0) return;
    const { report, videoGeometry, player } = linea;
    const schedule = report.makeScheduler(send);
    const burst = report.makeGeometryBurstScheduler(schedule);
    on(window, "message", player.handlePageMessage);
    for (const type of ["resize", "focus", "blur"]) on(window, type, burst);
    for (const type of ["fullscreenchange", "visibilitychange"]) on(document, type, burst);
    on(window, "pointermove", videoGeometry.pointerMoved, true);
    // What a video says of itself does not bubble.
    on(document, "seeked", schedule, true);
    every(report.REPORT_INTERVAL_MS, schedule);
    every(videoGeometry.GEOMETRY_PROBE_INTERVAL_MS, report.makeChangeDetector(report.readPlace, burst));
    every(videoGeometry.GEOMETRY_PROBE_INTERVAL_MS, report.makeChangeDetector(report.readTrack, schedule));
    every(ASK_INTERVAL_MS, ask);
    ask();
    schedule();
  }

  function stop() {
    last = null;
    for (const interval of intervals) clearInterval(interval);
    intervals.clear();
    for (const [target, type, run, capture] of listeners.splice(0)) target.removeEventListener(type, run, capture);
    linea.captions.hideCaptions(false);
  }

  /** The page goes, with its tab or to another: the app hears it now, and not by the silence after it. */
  function goodbye() {
    const report = intervals.size > 0 && chrome.runtime?.id && linea.report.makeReport({ hideCaptionsPref });
    if (report) chrome.runtime.sendMessage({ type: "LINEA_REPORT", report: linea.report.farewellOf(report) }).catch(() => {});
    stop();
  }

  function leave() {
    left = true;
    stop();
    unwatch();
    window.removeEventListener("pagehide", goodbye);
    window.removeEventListener("pageshow", begin);
    chrome.storage?.onChanged.removeListener(preferred);
  }

  /** The person took the consent back: nothing of the extension's is left running in the page. */
  function withdrawn() {
    leave();
    window.postMessage({ type: "LINEA_LEAVE" }, location.origin);
  }

  /** Not a look at the page before the person's yes, even in one the browser kept from when there was one. */
  async function begin() {
    const agreed = await linea.consent.given();
    if (left) return;
    if (agreed) start();
    else withdrawn();
  }

  function preferred(changes, area) {
    if (area === "sync" && changes.hideCaptions) hideCaptionsPref = changes.hideCaptions.newValue !== false;
  }

  window.addEventListener("pagehide", goodbye);
  // A page the browser kept whole, and gives back.
  window.addEventListener("pageshow", begin);
  chrome.storage.onChanged.addListener(preferred);
  chrome.storage.sync.get({ hideCaptions: true }).then((kept) => (hideCaptionsPref = kept.hideCaptions !== false), () => {});
  const unwatch = linea.consent.watch((agreed) => agreed || withdrawn());
  linea.leave = leave;
  begin();
})();
