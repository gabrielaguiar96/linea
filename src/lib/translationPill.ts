// The pill over the lyrics that tells of the translation, beside the audio sync's (`syncPill`).
import { type Locale, locale, t } from "./i18n";
import type { TranslationStatus } from "./state";

/** One pill over the lyrics, as `Pills` draws it. */
export interface Pill {
  /** Whose it is: the e2e reads it by `data-<of>-status`. */
  of: "sync" | "translation";
  text: string;
  /** The whole sentence the text stands for, or `null` where the text says it all. */
  label: string | null;
  /** How far the work is, where it is known: the ring fills to it instead of spinning. */
  percent: number | null;
  kind: "working" | "done" | "plain";
}

/** The pill of `status`: there while the translation is made, and gone as it comes, or as there is none, with no word of why:
 *  the lyrics are as they were, and there is nothing for the person to do. */
export function translationPill(status: TranslationStatus | null, loc: Locale = locale()): Pill | null {
  if (status?.status !== "translating") return null;
  return { of: "translation", text: t("translating", loc), label: t("translatingFull", loc), percent: null, kind: "working" };
}
