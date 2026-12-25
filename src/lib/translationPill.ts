// The pill over the lyrics that tells what the translation is doing, beside the audio sync's (`syncPill`) and by its rules:
// a short text, the step and the count in the label, the percent in the ring.
import { type Locale, type StringKey, locale, t } from "./i18n";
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

/** Why there is no translation, for a person: the reasons of an engine that cannot be had here. The others are none of
 *  their concern: lyrics already in their language, or in one no engine knows, are as they were. */
const REASONS: Record<string, StringKey> = {
  model: "translationNoModel",
  runtime: "translationNoRuntime",
  unsupported: "translationNoRuntime",
  "windows-runtime": "translationNoWindowsRuntime",
};

/**
 * The pill of `status`, or `null` for none. It works while the translator is prepared (the download's percent in the ring)
 * and while the lines come; done, it goes with no word, since the lines are there. An engine that cannot be had is said once
 * (`translationPillIsCue`).
 */
export function translationPill(status: TranslationStatus | null, loc: Locale = locale()): Pill | null {
  const pill = (text: StringKey, label: string, percent: number | null, kind: Pill["kind"]): Pill => ({ of: "translation", text: t(text, loc), label, percent, kind });
  switch (status?.status) {
    case "preparing": {
      // Nothing is known of a download that has not started, nor of a model that is loading: the ring spins.
      const downloading = status.percent > 0 && status.percent < 100;
      const step = downloading ? ` · ${t("translationDownloading", loc)} ${Math.round(status.percent)}%` : "";
      return pill("translationPreparing", `${t("translationPreparingFull", loc)}${step}`, downloading ? status.percent : null, "working");
    }
    case "translating": {
      const label = t("translatingFull", loc).replace("{done}", String(status.done)).replace("{total}", String(status.total));
      return pill("translating", label, status.total > 0 ? Math.min(100, (100 * status.done) / status.total) : null, "working");
    }
    case "unavailable": {
      const reason = REASONS[status.reason];
      return reason === undefined ? null : pill("translationUnavailable", t(reason, loc), null, "plain");
    }
    default:
      return null;
  }
}

/** Whether it is said once and then gone, as an ended sync's word (`syncPillIsCue`). */
export function translationPillIsCue(status: TranslationStatus | null): boolean {
  return status?.status === "unavailable";
}
