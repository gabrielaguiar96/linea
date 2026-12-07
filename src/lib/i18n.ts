// Every string on screen, in English and Brazilian Portuguese, picked by the system language.

export type Locale = "pt-BR" | "en";

const en = {
  nothingPlaying: "Nothing playing",
  playSomething: "Play a song in any player",
  loadingLyrics: "Looking for the lyrics…",
  noLyrics: "No lyrics for this song",
  retrying: "Lyrics sources unreachable. Trying again…",
  unsynced: "These lyrics have no timing",
  play: "Play",
  pause: "Pause",
  next: "Next",
  previous: "Previous",
  seek: "Seek",
  close: "Close",
  dock: "Shrink to a bar",
  expand: "Expand",
} as const;

export type StringKey = keyof typeof en;

export const STRINGS: Record<Locale, Record<StringKey, string>> = {
  en,
  "pt-BR": {
    nothingPlaying: "Nada tocando",
    playSomething: "Toque uma música em qualquer player",
    loadingLyrics: "Procurando a letra…",
    noLyrics: "Sem letra para esta música",
    retrying: "As fontes de letra não respondem. Tentando de novo…",
    unsynced: "Esta letra não tem tempo",
    play: "Tocar",
    pause: "Pausar",
    next: "Próxima",
    previous: "Anterior",
    seek: "Buscar posição",
    close: "Fechar",
    dock: "Encolher para barra",
    expand: "Expandir",
  },
};

/** The first system language decides: any Portuguese reads pt-BR, anything else English. */
export function localeFrom(languages: readonly string[]): Locale {
  return languages[0]?.toLowerCase().startsWith("pt") ? "pt-BR" : "en";
}

export function locale(): Locale {
  if (typeof navigator === "undefined") return "en";
  return localeFrom(navigator.languages?.length ? navigator.languages : [navigator.language]);
}

export function t(key: StringKey, loc: Locale = locale()): string {
  return STRINGS[loc][key];
}
