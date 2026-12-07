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
  expandWide: "Expand — two columns",
  expandColumn: "Expand — one column",
  trackProgress: "Track progress",
  goToLine: "Go to line",
  approximateTiming: "Approximate timing",
  noLyricsTitle: "No lyrics available",
  stalledTitle: "The lyrics did not load",
  stalledDetail: "Check your connection",
  retry: "Try again",
  instrumental: "Instrumental",
  of: "of",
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
    expandWide: "Expandir — duas colunas",
    expandColumn: "Expandir — uma coluna",
    trackProgress: "Progresso da faixa",
    goToLine: "Ir para a linha",
    approximateTiming: "Sincronia aproximada",
    noLyricsTitle: "Sem letra disponível",
    stalledTitle: "A letra não carregou",
    stalledDetail: "Verifique sua conexão",
    retry: "Tentar de novo",
    instrumental: "Trecho instrumental",
    of: "de",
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
