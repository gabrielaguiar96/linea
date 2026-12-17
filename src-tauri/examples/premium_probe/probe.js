// The Premium probe's script (docs/plans/2026-12-17-youtube-premium-login.md, Task 1), in every frame:
// WebView2 runs initialization scripts in child frames too. A measurement on a fresh profile with no
// account: it reads cookie names only, never a value.
// - In YouTube's frame: does `document.cookie` show `LINEA_PROBE` (planted in `.youtube.com` in first
//   party before the frame loaded), and does a cookie the frame writes itself (`LINEA_SET`) stick? Read
//   at the document's start and again 8 s later (YouTube's own cookies included), and posted to the
//   parent frame.
// - In the player's frame (`http://localhost:<port>`): relays those posts to the gate server's
//   `/gate-record`, the only place this frame may connect to.
(() => {
  "use strict";
  const host = window.location.host;
  if (host === "www.youtube.com") {
    try {
      document.cookie = "LINEA_SET=1; Secure; SameSite=None; Path=/";
    } catch (e) {
      // A refusal reads as `set: false` below.
    }
    const read = async (phase) => {
      const names = document.cookie
        .split(";")
        .map((pair) => pair.trim().split("=")[0])
        .filter(Boolean);
      let access = null;
      try {
        access = typeof document.hasStorageAccess === "function" ? await document.hasStorageAccess() : "no-api";
      } catch (e) {
        access = "error";
      }
      const record = { phase, path: window.location.pathname, names, probe: names.includes("LINEA_PROBE"), set: names.includes("LINEA_SET"), access };
      window.parent.postMessage({ lineaPremiumProbe: record }, "*");
    };
    void read("early");
    setTimeout(() => void read("late"), 8000);
  } else if (host.startsWith("localhost:")) {
    window.addEventListener("message", (event) => {
      if (event.origin !== "https://www.youtube.com" || !event.data || !event.data.lineaPremiumProbe) return;
      const line = JSON.stringify(Object.assign({ kind: "cookie", wallMs: Date.now() }, event.data.lineaPremiumProbe));
      fetch("/gate-record", { method: "POST", body: line }).catch(() => {});
    });
  }
})();
