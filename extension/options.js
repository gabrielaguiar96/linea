// Origem: lyric-overlay-plus 88cc64d6:browser-extension/options.js
// The extension's page. The lyrics on the video are the app's to keep: this shows what it says, and asks it to change it.
(() => {
  const ASK_AGAIN_MS = 2_000;
  const at = (id) => document.getElementById(id);
  const say = (name) => chrome.i18n.getMessage(name);
  const [attach, captions, status] = [at("attach"), at("hide-captions"), at("status")];
  // Only the last answer asked for counts: an older one may come after a press.
  let asked = 0;

  async function ask(preferences) {
    const turn = ++asked;
    const kept = await chrome.runtime.sendMessage({ type: "LINEA_PREFERENCES", preferences }).catch(() => null);
    if (turn !== asked) return;
    attach.disabled = !kept;
    if (kept) attach.checked = kept.attachToVideo;
    const told = say(kept ? "connected" : "notFound");
    if (status.textContent !== told) status.textContent = told;
  }

  document.documentElement.lang = chrome.i18n.getUILanguage();
  for (const element of document.querySelectorAll("[data-message]")) element.textContent = say(element.dataset.message);
  attach.addEventListener("change", () => ask({ attachToVideo: attach.checked }));
  captions.addEventListener("change", () => chrome.storage.sync.set({ hideCaptions: captions.checked }));
  chrome.storage.sync.get({ hideCaptions: true }).then((kept) => (captions.checked = kept.hideCaptions));
  setInterval(() => ask({}), ASK_AGAIN_MS);
  ask({});
})();
