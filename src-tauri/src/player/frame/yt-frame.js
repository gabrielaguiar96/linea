// The frame that holds the official YouTube player (plan 5), served from http://localhost by
// player::frame. The server writes the page: this script, then the IFrame Player API's tag (or the fake
// player's), and the parent origins in <html data-parent-origins>, so the page has no inline script.
// The message protocol with the parent comes with Task 6; this script creates the one player, with the
// exact playerVars of the YouTube rules, and announces it to the scripts of its own page.
(() => {
  "use strict";
  const parentOrigins = (document.documentElement.dataset.parentOrigins || "").split(" ").filter(Boolean);
  const frame = { player: null, parentOrigins };
  window.lineaFrame = frame;
  const announce = (name, detail) => window.dispatchEvent(new CustomEvent(name, { detail }));

  // The API calls this global once it has loaded.
  window.onYouTubeIframeAPIReady = () => {
    frame.player = new YT.Player("player", {
      width: "100%",
      height: "100%",
      // Only these: nothing hides, skips or blocks ads, and the YouTube controls stay on.
      playerVars: {
        playsinline: 1,
        enablejsapi: 1,
        origin: window.location.origin,
        widget_referrer: "https://app.linea.desktop",
      },
      events: {
        onReady: () => announce("linea-frame:ready", frame.player),
        onStateChange: (event) => announce("linea-frame:state", event.data),
        onError: (event) => announce("linea-frame:error", event.data),
      },
    });
  };
})();
