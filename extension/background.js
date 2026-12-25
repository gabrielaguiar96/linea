// Origem: lyric-overlay-plus 88cc64d6:browser-extension/background.js
// The extension's only way to the app: a page's own requests to this machine are not its to make.
const APP = "http://127.0.0.1:17931/v1/";
const FETCH_TIMEOUT_MS = 1_200;

/** The app's answer; `null` when it is closed, or refuses. */
async function ask(route, body) {
  try {
    const answer = await fetch(APP + route, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(FETCH_TIMEOUT_MS),
    });
    return answer.ok ? await answer.json() : null;
  } catch {
    return null;
  }
}

/** Where the page starts in the browser's window, by one place of the pointer. The pointer's own stays in the browser. */
const pageAt = ({ x, y, clientX, clientY }, zoom) => ({ x: x - clientX * zoom, y: y - clientY * zoom });

/** A tab's report, with what its page cannot know: which tab it is, and its zoom. */
async function report({ geometry, ...said }, tabId) {
  if (!geometry) return ask("report", { ...said, geometry: null, tabId });
  const zoom = await chrome.tabs.getZoom(tabId).catch(() => null);
  // The tab is gone meanwhile.
  if (zoom === null) return null;
  const { pointer, ...raw } = geometry;
  return ask("report", { ...said, geometry: { ...raw, zoom, pageAt: pointer ? pageAt(pointer, zoom) : null }, tabId });
}

function asked(message, sender) {
  const own = sender.url?.startsWith(chrome.runtime.getURL("")) === true;
  if (message?.type === "LINEA_REPORT" && !own && sender.tab) return report(message.report, sender.tab.id);
  // The person's choice is the extension's own page to change, never a site's.
  if (message?.type === "LINEA_PREFERENCES" && own) return ask("preferences", message.preferences);
  return null;
}

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  const answer = asked(message, sender);
  if (!answer) return false;
  answer.then(respond);
  return true;
});

// Tabs that were open before the extension have none of its scripts, and no page is reloaded for them.
chrome.runtime.onInstalled.addListener(async ({ reason }) => {
  if (reason !== "install" && reason !== "update") return;
  for (const { matches, js, world } of chrome.runtime.getManifest().content_scripts) {
    for (const tab of await chrome.tabs.query({ url: matches })) {
      // A tab that is asleep or closing takes none.
      chrome.scripting.executeScript({ target: { tabId: tab.id }, files: js, world: world ?? "ISOLATED" }).catch(() => {});
    }
  }
});
