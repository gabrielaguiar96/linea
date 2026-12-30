import type { SearchResult } from "../lib/state";

/** What the search tab shows. `error` is the command's code (`network | changed`). */
export interface SearchView {
  query: string;
  results: SearchResult[] | null;
  error: string | null;
  searching: boolean;
}

export interface SearchSession {
  get(): SearchView;
  /** Calls `listener` now and at every change; returns the unsubscribe. */
  subscribe(listener: (view: SearchView) => void): () => void;
  setQuery(query: string): void;
  /** As it was before anything was typed: a search on its way does not land. */
  clear(): void;
  /** Searches the current query. Only the last search lands. */
  run(): Promise<void>;
  /** The search that failed, again: what is in the field, or what it had, if it was cleared meanwhile. */
  retry(): Promise<void>;
}

/**
 * The YouTube search of one stay in the mode, owned by the surface and not by the search tab: the
 * query and the results outlive a switch to the lyrics or the queue, so coming back costs no new
 * search. `search` is `player_search`; `null` (the snapshot rig) shows
 * `initial` as is and never searches.
 */
export function createSearchSession(
  search: ((query: string) => Promise<SearchResult[]>) | null,
  initial: Partial<SearchView> | null = null,
): SearchSession {
  let view: SearchView = {
    query: initial?.query ?? "",
    results: initial?.results ?? null,
    error: initial?.error ?? null,
    searching: initial?.searching ?? false,
  };
  const listeners = new Set<(view: SearchView) => void>();
  let generation = 0;
  let last = view.query;

  const set = (next: Partial<SearchView>) => {
    view = { ...view, ...next };
    for (const listener of listeners) listener(view);
  };

  const session: SearchSession = {
    get: () => view,
    subscribe(listener) {
      listeners.add(listener);
      listener(view);
      return () => listeners.delete(listener);
    },
    setQuery: (query) => set({ query }),
    clear() {
      generation++;
      set({ query: "", results: null, error: null, searching: false });
    },
    async run() {
      const asked = view.query.trim();
      if (asked === "" || search === null) return;
      last = asked;
      const mine = ++generation;
      set({ searching: true, error: null });
      try {
        const found = await search(asked);
        if (mine === generation) set({ results: found, searching: false });
      } catch (code) {
        if (mine === generation) set({ results: null, error: typeof code === "string" ? code : "network", searching: false });
      }
    },
    retry() {
      if (view.query.trim() === "") set({ query: last });
      return session.run();
    },
  };
  return session;
}
