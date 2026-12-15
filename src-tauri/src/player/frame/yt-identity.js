// linea-identity-probe: test instrumentation of the real-YouTube e2e (plan 5, Task 8; owner's
// decision 7), loaded by the frame page of control builds only (player::frame). Release builds
// neither load nor serve it.
//
// parent → frame `{ linea: 1, identity: true }`, only from `window.parent` and only from the parent
// origins (<html data-parent-origins>): the frame answers that origin with
// `{ linea: 1, identity: { origin, referrer, playerSrc } }`: its own origin, the Referer the page gave
// it, and the URL of YouTube's frame (the IFrame API's iframe takes the `#player` element's place),
// which carries `origin`, `widget_referrer` and `gporigin`. Read-only.
(() => {
  "use strict";
  const parentOrigins = (document.documentElement.dataset.parentOrigins || "").split(" ").filter(Boolean);
  window.addEventListener("message", (event) => {
    if (event.source !== window.parent || !parentOrigins.includes(event.origin)) return;
    const data = event.data;
    if (!data || data.linea !== 1 || data.identity !== true) return;
    const player = document.getElementById("player");
    const playerSrc = player && player.tagName === "IFRAME" ? player.src : null;
    window.parent.postMessage({ linea: 1, identity: { origin: window.location.origin, referrer: document.referrer, playerSrc } }, event.origin);
  });
})();
