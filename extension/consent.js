// The person's yes, and nothing goes on without it: no script of the extension is in a page, and nothing goes to the app.
// This browser keeps it, and takes it to no other.
(() => {
  const linea = (globalThis.__linea ??= {});
  /** Of what `options.html` says is read, where it goes and what for. More than that is another number, and asks again. */
  const VERSION = 1;

  const kept = async () => (await chrome.storage.local.get({ consent: 0 })).consent;

  linea.consent = {
    VERSION,
    given: () => kept().then((version) => version === VERSION, () => false),
    /** The yes was to less than is read now. */
    outgrown: async () => ![0, VERSION].includes(await kept()),
    give: () => chrome.storage.local.set({ consent: VERSION }),
    takeBack: () => chrome.storage.local.remove("consent"),
    /** `run` with whether there is one, each time it changes. Gives what stops it. */
    watch: (run) => {
      const changed = (changes, area) => area === "local" && changes.consent && run(changes.consent.newValue === VERSION);
      chrome.storage.onChanged.addListener(changed);
      return () => chrome.storage?.onChanged.removeListener(changed);
    },
  };
})();
