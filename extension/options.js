// Origem: lyric-overlay-plus 88cc64d6:browser-extension/options.js
// The extension's one page: what it asks of the person before anything else, and then its switches. The lyrics on the video
// are the app's to keep: this shows what it says, and asks it to change it.
(() => {
  const { consent } = globalThis.__linea;
  const ASK_AGAIN_MS = 2_000;
  const at = (id) => document.getElementById(id);
  const say = (name) => chrome.i18n.getMessage(name);
  const VIEWS = ["ask", "off", "on"];
  const [attach, captions, status] = [at("attach"), at("hide-captions"), at("status")];
  let shown = null;
  // Only the last answer asked for counts: an older one may come after a press.
  let asked = 0;

  /** `moved`: the person's press went away with the last view, and the keyboard's place with it. */
  function show(view, moved = false) {
    shown = view;
    for (const id of VIEWS) at(id).hidden = id !== view;
    if (moved) at(view).querySelector("h1").focus();
    if (view === "on") ask({});
  }

  async function ask(preferences) {
    const turn = ++asked;
    const answer = await chrome.runtime.sendMessage({ type: "LINEA_PREFERENCES", preferences }).catch(() => null);
    if (turn !== asked) return;
    const kept = answer?.taken ? null : answer;
    attach.disabled = !kept;
    if (kept) attach.checked = kept.attachToVideo;
    const told = say(kept ? "connected" : answer?.taken ? "portTaken" : "notFound");
    if (status.textContent !== told) status.textContent = told;
  }

  document.documentElement.lang = chrome.i18n.getUILanguage();
  for (const element of document.querySelectorAll("[data-message]")) element.textContent = say(element.dataset.message);
  attach.addEventListener("change", () => ask({ attachToVideo: attach.checked }));
  captions.addEventListener("change", () => chrome.storage.sync.set({ hideCaptions: captions.checked }));
  chrome.storage.sync.get({ hideCaptions: true }).then((kept) => (captions.checked = kept.hideCaptions));
  at("agree").addEventListener("click", consent.give);
  at("withdraw").addEventListener("click", consent.takeBack);
  // No is what there was before it was asked: nothing is kept, and closing the page says the same.
  at("decline").addEventListener("click", () => show("off", true));
  at("review").addEventListener("click", () => show("ask", true));
  // Said here or in another of these pages.
  consent.watch((agreed) => show(agreed ? "on" : "off", document.hasFocus()));
  consent.given().then((agreed) => show(agreed ? "on" : "ask"));
  setInterval(() => shown === "on" && ask({}), ASK_AGAIN_MS);
})();
