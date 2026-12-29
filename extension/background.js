// Origem: lyric-overlay-plus 88cc64d6:browser-extension/background.js
// The extension's only way to the app: a page's own requests to this machine are not its to make.
importScripts("consent.js", "content-scripts.js");
const { consent, contentScripts } = globalThis.__linea;
const APP = "http://127.0.0.1:17931/v1/";
const FETCH_TIMEOUT_MS = 1_200;
/** `BROWSER_FRESH_MS` in the app. */
const APP_GOES_BY_IT_MS = 1_500;

const reach = (route, body) =>
  fetch(APP + route, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(FETCH_TIMEOUT_MS),
  });

/** The app's answer; `null` when it is closed, or refuses. */
async function post(route, body) {
  try {
    const answer = await reach(route, body);
    return answer.ok ? await answer.json() : null;
  } catch {
    return null;
  }
}

/** What the app keeps, for the extension's page. `{ taken: true }`: something answers there, and it is not Linea. `null`: nobody
 *  answers, or there is no consent, and then the app is not asked. */
async function preferences(body) {
  if (!(await consent.given())) return null;
  const answer = await reach("preferences", body).catch(() => null);
  if (!answer) return null;
  const kept = answer.ok ? await answer.json().catch(() => null) : null;
  return typeof kept?.attachToVideo === "boolean" ? kept : { taken: true };
}

/** Of each tab, what the app was told last, and its answer. */
const told = new Map();

async function tell(body) {
  if (!(await consent.given())) return null;
  const answer = post("report", body);
  told.set(body.tabId, { body, answer });
  return answer;
}

/** The consent was taken back. The app goes by what it was told last until it is old, and the lyrics would stay on the video
 *  meanwhile: it hears that again as of a page that goes, with nothing read since. */
async function farewell() {
  const last = [...told.values()].filter(({ body }) => Date.now() - body.positionAtMs < APP_GOES_BY_IT_MS);
  told.clear();
  await Promise.all(last.map(async ({ body, answer }) => {
    // After what was on its way, or that would be the last word.
    await answer;
    await post("report", { ...body, pageVisible: false, windowFocused: false, geometry: null });
  }));
}

/** Where the page starts in the browser's window, by one place of the pointer. The pointer's own stays in the browser. */
const pageAt = ({ x, y, clientX, clientY }, zoom) => ({ x: x - clientX * zoom, y: y - clientY * zoom });

/** A tab's report, with what its page cannot know: which tab it is, and its zoom. */
async function report({ geometry, ...said }, tabId) {
  if (!geometry) return tell({ ...said, geometry: null, tabId });
  const zoom = await chrome.tabs.getZoom(tabId).catch(() => null);
  // The tab is gone meanwhile.
  if (zoom === null) return null;
  const { pointer, ...raw } = geometry;
  return tell({ ...said, geometry: { ...raw, zoom, pageAt: pointer ? pageAt(pointer, zoom) : null }, tabId });
}

function asked(message, sender) {
  const own = sender.url?.startsWith(chrome.runtime.getURL("")) === true;
  if (message?.type === "LINEA_REPORT" && !own && sender.tab) return report(message.report, sender.tab.id);
  // The person's choice is the extension's own page to change, never a site's.
  if (message?.type === "LINEA_PREFERENCES" && own) return preferences(message.preferences);
  return null;
}

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  const answer = asked(message, sender);
  if (!answer) return false;
  answer.then(respond);
  return true;
});

/** The scripts are in YouTube's pages with the person's consent, and only with it. */
async function settle() {
  const agreed = await consent.given();
  const there = (await chrome.scripting.getRegisteredContentScripts()).map(({ id }) => id);
  if (there.length > 0) await chrome.scripting.unregisterContentScripts({ ids: there });
  // The ones that already run hear of it by themselves, and leave (`lifecycle.js`).
  if (!agreed) return;
  await chrome.scripting.registerContentScripts(contentScripts);
  // Tabs that were open before have none of them, and no page is reloaded for them.
  for (const { matches, js, world } of contentScripts) {
    for (const tab of await chrome.tabs.query({ url: matches })) {
      // A tab that is asleep or closing takes none.
      chrome.scripting.executeScript({ target: { tabId: tab.id }, files: js, world }).catch(() => {});
    }
  }
}

/** One at a time, each by what the person says then. */
let settling = Promise.resolve();
const settleNext = () => (settling = settling.then(settle, settle));

consent.watch((agreed) => {
  if (!agreed) farewell();
  settleNext();
});
chrome.runtime.onInstalled.addListener(async ({ reason }) => {
  if (reason !== "install" && reason !== "update") return;
  settleNext();
  // It asks once, and again only who agreed to less: the toolbar's button opens the same page to who said no.
  if (reason === "install" || (await consent.outgrown())) chrome.tabs.create({ url: chrome.runtime.getURL("options.html") });
});
