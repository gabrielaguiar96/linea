// The gate's probe: posts each report to the gate, and keeps what went wrong for the test to read.
globalThis.lastError = null;
chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
  fetch("http://127.0.0.1:17930/v1/report", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ ...message, tabId: sender.tab?.id ?? null }),
  })
    .then((response) => sendResponse({ status: response.status }))
    .catch((error) => {
      globalThis.lastError = String(error);
      sendResponse({ error: String(error) });
    });
  return true;
});
