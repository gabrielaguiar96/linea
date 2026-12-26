// One song's lyrics, by their number in a catalog: their translation, made once and kept for everyone. It never knows who asks.
import { DurableObject } from "cloudflare:workers";
import type { Answered, Source } from "./contract";
import { fits, mostCost, translate, VERSION } from "./model";
import { find } from "./sources";
import { versesOf } from "./verses";

/** Of one version of the request: after so many answers that are none, the lyrics stay with what they had, if anything, and
 *  nobody pays for them again. */
const MOST_REJECTED = 2;
/** How long the lyrics are left alone after such an answer. */
const REST_REJECTED_S = 24 * 60 * 60;
/** The same, after each call for them that failed and may have been paid for: a bad hour of the API's is over by then, and lyrics
 *  that fail every time are not paid for for ever. After the last, as with the answers that are none. */
const RESTS_FAILED_S = [60 * 60, 24 * 60 * 60, 7 * 24 * 60 * 60];
/** The same, after the model took them for no song, which costs nothing. */
const REST_REFUSED_S = 60 * 60;
const ASK_AGAIN_S = 60;

type Lines = Answered["lines"];
/** `counts`: as a new song, for who asked. Not where it cost nothing: the catalog or the model could not be had, the month is
 *  spent, the lyrics are no song's, or it was being made for another request already. `refused`: who asked may have no new
 *  song now, and this is one. */
export type Answer = ({ lines: Lines } | { later: number; refused?: true }) & { counts: boolean };
interface Failed {
  version: number;
  /** How many answers were none. */
  rejected: number;
  /** How many calls failed and may have been paid for. */
  cut: number;
  /** When they may be asked for again. */
  until: number;
}
/** Whether who asks may have one more new song: 0, or in how many seconds. */
type Admit = () => Promise<number>;

export class Lyrics extends DurableObject<Env> {
  /** The one being made, by its target: whoever asks meanwhile waits for the same one. */
  private readonly making = new Map<string, Promise<Answer>>();

  private get kv() {
    return this.ctx.storage.kv;
  }

  private failed(target: string): Failed {
    const failed = this.kv.get<Failed>(`failed:${target}`);
    return failed?.version === VERSION ? failed : { version: VERSION, rejected: 0, cut: 0, until: 0 };
  }

  private kept(target: string) {
    return this.kv.get<{ version: number; lines: Lines }>(`kept:${target}`);
  }

  /** The translation, made now if there is none, or none of this version. It goes on, and is kept, even if whoever asked is
   *  gone. `admit` is asked only where it is a new song, and only of who has it made. */
  async translate(source: Source, id: number, target: string, admit: Admit): Promise<Answer> {
    for (;;) {
      const under_way = this.making.get(target);
      if (!under_way) break;
      const made = await under_way;
      // Refused to another, not to this one: it asks for itself.
      if (!("later" in made && made.refused)) return this.given(target, { ...made, counts: false });
    }
    const made = this.make(source, id, target, admit)
      .catch((): Answer => ({ later: ASK_AGAIN_S, counts: true }))
      .finally(() => this.making.delete(target));
    this.making.set(target, made);
    this.ctx.waitUntil(made);
    return this.given(target, await made);
  }

  /** What is given in the end, whatever came of the call: nothing of lyrics withdrawn meanwhile, and the translation of
   *  another version while there is none of this one. */
  private given(target: string, answer: Answer): Answer {
    const { counts } = answer;
    if (this.kv.get("withdrawn")) return { lines: {}, counts };
    const kept = "later" in answer && this.kept(target);
    return kept ? { lines: kept.lines, counts } : answer;
  }

  private async make(source: Source, id: number, target: string, admit: Admit): Promise<Answer> {
    if (this.kv.get("withdrawn")) return { lines: {}, counts: false };
    const old = this.kept(target);
    if (old?.version === VERSION) return { lines: old.lines, counts: false };
    const rest = Math.ceil((this.failed(target).until - Date.now()) / 1_000);
    if (rest > 0) return { later: rest, counts: false };
    const gate = this.env.GATE.getByName("gate");
    const wait = await gate.waitFor(source);
    if (wait > 0) return { later: wait, counts: false };
    // Lyrics that are kept are no new song of anybody's, though a new version makes them again: only the month's money holds that.
    const refused = old ? 0 : await admit();
    if (refused > 0) return { later: refused, refused: true, counts: false };
    const found = await find(source, id);
    if ("later" in found) {
      if (found.busy) await gate.leaveAlone(source, found.later);
      return { later: found.later, counts: false };
    }
    const verses = "none" in found ? new Map<string, string>() : await versesOf(found.lyrics);
    const texts = [...verses.values()];
    // Not kept: it would be a thing kept for each number anybody sends. It counts, so that nobody goes through the numbers.
    if (texts.length === 0) return { lines: {}, counts: true };
    if (!fits(texts)) return this.keep(target, {}, false);

    const reserved = await gate.reserve(mostCost(texts, target));
    if ("later" in reserved) return { later: reserved.later, counts: false };
    const said = await translate(texts, target, this.env.ANTHROPIC_API_KEY);
    if (said.cost !== null) await gate.settle(reserved.id, said.cost);
    const failed = this.failed(target);
    if ("later" in said) {
      if (said.busy) await gate.leaveAlone("model", said.later);
      if (said.cost === 0) return said.busy ? { later: said.later, counts: false } : this.rest(target, REST_REFUSED_S, failed, false);
      const seconds = RESTS_FAILED_S[failed.cut];
      return seconds ? this.rest(target, seconds, { ...failed, cut: failed.cut + 1 }, true) : this.keep(target, old?.lines ?? {});
    }
    if ("other" in said) return this.keep(target, {});
    if ("rejected" in said) {
      const rejected = failed.rejected + 1;
      return rejected < MOST_REJECTED ? this.rest(target, REST_REJECTED_S, { ...failed, rejected }, true) : this.keep(target, old?.lines ?? {});
    }
    const lines: Lines = {};
    for (const [at, [key, text]] of [...verses].entries()) {
      const line = said.lines[at]!;
      if (line !== "" && line.toLowerCase() !== text.toLowerCase()) lines[key] = line;
    }
    return this.keep(target, lines);
  }

  private keep(target: string, lines: Lines, counts = true): Answer {
    // Withdrawn while it was being made: nothing is written over that.
    if (!this.kv.get("withdrawn")) {
      this.kv.delete(`failed:${target}`);
      this.kv.put(`kept:${target}`, { version: VERSION, lines });
    }
    return { lines, counts };
  }

  /** Nobody asks the model for them again for `seconds`. */
  private rest(target: string, seconds: number, failed: Failed, counts: boolean): Answer {
    if (!this.kv.get("withdrawn")) this.kv.put(`failed:${target}`, { ...failed, until: Date.now() + seconds * 1_000 } satisfies Failed);
    return { later: seconds, counts };
  }

  /** Somebody with a right to the lyrics asked for it: what is kept goes, and they are never translated again. */
  withdraw(): void {
    for (const [key] of [...this.kv.list()]) this.kv.delete(key);
    this.kv.put("withdrawn", true);
  }
}
