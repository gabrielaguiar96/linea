// Origem: lyric-overlay-plus 88cc64d6:browser-extension/lifecycle.js
// The reports of this page, from its first moment to its last.
(() => {
  const linea = (globalThis.__linea ??= {});
  // Injected again (the extension was updated): the old one cannot reach the extension any more, and gives its place.
  linea.leave?.();

  const intervals = new Set();
  const listeners = [];
  let hideCaptionsPref = true;

  const every = (ms, run) => intervals.add(setInterval(run, ms));
  const on = (target, type, run, capture = false) => {
    target.addEventListener(type, run, capture);
    listeners.push([target, type, run, capture]);
  };

  async function send() {
    const report = linea.report.makeReport({ hideCaptionsPref });
    if (!report) return linea.captions.hideCaptions(false);
    // The extension was updated or removed, and this page's script left behind.
    if (!chrome.runtime?.id) return leave();
    const reply = await chrome.runtime.sendMessage({ type: "LINEA_REPORT", report }).catch(() => null);
    linea.captions.hideCaptions(reply?.hideCaptions === true);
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
    schedule();
  }

  function stop() {
    for (const interval of intervals) clearInterval(interval);
    intervals.clear();
    for (const [target, type, run, capture] of listeners.splice(0)) target.removeEventListener(type, run, capture);
    linea.captions.hideCaptions(false);
  }

  /** The page goes, with its tab or to another: the app hears it now, and not by the silence after it. */
  function goodbye() {
    const report = intervals.size > 0 && chrome.runtime?.id && linea.report.makeReport({ hideCaptionsPref });
    if (report) chrome.runtime.sendMessage({ type: "LINEA_REPORT", report: { ...report, pageVisible: false, windowFocused: false, geometry: null } }).catch(() => {});
    stop();
  }

  function leave() {
    stop();
    window.removeEventListener("pagehide", goodbye);
    window.removeEventListener("pageshow", start);
    chrome.storage?.onChanged.removeListener(preferred);
  }

  function preferred(changes, area) {
    if (area === "sync" && changes.hideCaptions) hideCaptionsPref = changes.hideCaptions.newValue !== false;
  }

  window.addEventListener("pagehide", goodbye);
  // A page the browser kept whole, and gives back.
  window.addEventListener("pageshow", start);
  chrome.storage.onChanged.addListener(preferred);
  chrome.storage.sync.get({ hideCaptions: true }).then((kept) => (hideCaptionsPref = kept.hideCaptions !== false), () => {});
  linea.leave = leave;
  start();
})();
