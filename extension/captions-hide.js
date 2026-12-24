// YouTube's own captions go away while the lyrics are on the video, and only as long as the app says so.
(() => {
  const linea = (globalThis.__linea ??= {});
  const STYLE_ID = "linea-hide-captions";

  function hideCaptions(hide) {
    const style = document.getElementById(STYLE_ID);
    if (!hide) return style?.remove();
    if (style) return;
    const added = document.createElement("style");
    added.id = STYLE_ID;
    added.textContent = ".ytp-caption-window-container { display: none !important; }";
    document.documentElement.append(added);
  }

  linea.captions = { STYLE_ID, hideCaptions };
})();
