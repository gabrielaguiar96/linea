// One song's lyrics, by their number in a catalog: their translation, made once and kept for everyone. It never knows who asks.
import { DurableObject } from "cloudflare:workers";
import type { Answered, Source } from "./contract";
import { fits, mostCost, translate, VERSION } from "./model";
import { find } from "./sources";
import { versesOf } from "./verses";

/** Of one version of the request: after these, the lyrics stay with what they had, if anything, and nobody pays for them again. */
const MOST_REJECTED = 2;
/** How long the lyrics are left alone after an answer that was paid for and is none. */
const REST_REJECTED_S = 24 * 60 * 60;
/** The same, after a call for them that failed and may have been paid for, or that the model takes for no song. */
const REST_FAILED_S = 60 * 60;
const ASK_AGAIN_S = 60;

type Lines = Answered["lines"];
/** `counts`: as a new song, for who asked. Not where it cost nothing: the catalog or the model could not be had, the month is
 *  spent, or it was being made for another request already. */
export type Answer = ({ lines: Lines } | { later: number }) & { counts: boolean };
/** What the lyrics have with nothing asked of anybody. `current`: there is nothing better to ask for, now. */
export type Standing = { lines: Lines; current: boolean } | { later: number };
interface Failed {
  version: number;
  /** How many answers were rejected. */
  rejected: number;
  /** When they may be asked for again. */
  until: number;
}

export class Lyrics extends DurableObject<Env> {
  /** The one being made, by its target: whoever asks meanwhile waits for the same one. */
  private readonly making = new Map<string, Promise<Answer>>();

  private get kv() {
    return this.ctx.storage.kv;
  }

  private failed(target: string): Failed | undefined {
    const failed = this.kv.get<Failed>(`failed:${target}`);
    return failed?.version === VERSION ? failed : undefined;
  }

  private known(target: string): Standing | null {
    if (this.kv.get("withdrawn")) return { lines: {}, current: true };
    const kept = this.kv.get<{ version: number; lines: Lines }>(`kept:${target}`);
    const rest = Math.ceil(((this.failed(target)?.until ?? 0) - Date.now()) / 1_000);
    if (kept) return { lines: kept.lines, current: kept.version === VERSION || rest > 0 };
    return rest > 0 ? { later: rest } : null;
  }

  /** What there is, if anything, and nobody pays for: what is kept, the wait after a failure, or what comes of the call that is
   *  being made. */
  async standing(target: string): Promise<Standing | null> {
    const known = this.known(target);
    const making = known === null && this.making.get(target);
    if (!making) return known;
    const made = await making;
    return "lines" in made ? { lines: made.lines, current: true } : { later: made.later };
  }

  /** The translation, made now if there is none. It goes on, and is kept, even if whoever asked is gone. */
  translate(source: Source, id: number, target: string): Promise<Answer> {
    const under_way = this.making.get(target);
    if (under_way) return under_way.then((made) => ({ ...made, counts: false }));
    const made = this.make(source, id, target)
      .catch((): Answer => ({ later: ASK_AGAIN_S, counts: true }))
      .finally(() => this.making.delete(target));
    this.making.set(target, made);
    this.ctx.waitUntil(made);
    return made;
  }

  private async make(source: Source, id: number, target: string): Promise<Answer> {
    const known = this.known(target);
    const old = known && "lines" in known ? known : null;
    if (old?.current) return { lines: old.lines, counts: false };
    if (known && "later" in known) return { later: known.later, counts: false };
    const gate = this.env.GATE.getByName("gate");
    const wait = await gate.waitFor(source);
    if (wait > 0) return { later: wait, counts: false };
    const found = await find(source, id);
    if ("later" in found) {
      if (found.busy) await gate.leaveAlone(source, found.later);
      return { later: found.later, counts: false };
    }
    const verses = "none" in found ? new Map<string, string>() : await versesOf(found.lyrics);
    const texts = [...verses.values()];
    // Not kept: it would be a thing kept for each number anybody sends. It counts, so that nobody goes through the numbers.
    if (texts.length === 0) return { lines: {}, counts: true };
    if (!fits(texts)) return this.keep(target, {});

    const reserved = await gate.reserve(mostCost(texts, target));
    if ("later" in reserved) return { later: reserved.later, counts: false };
    const said = await translate(texts, target, this.env.ANTHROPIC_API_KEY);
    if (said.cost !== null) await gate.settle(reserved.id, said.cost);
    if ("later" in said) {
      if (said.busy) await gate.leaveAlone("model", said.later);
      if (said.cost === 0 && said.busy) return { later: said.later, counts: false };
      return this.rest(target, REST_FAILED_S, this.failed(target)?.rejected ?? 0, said.cost !== 0);
    }
    if ("other" in said) return this.keep(target, {});
    if ("rejected" in said) {
      const rejected = (this.failed(target)?.rejected ?? 0) + 1;
      return rejected < MOST_REJECTED ? this.rest(target, REST_REJECTED_S, rejected, true) : this.keep(target, old?.lines ?? {});
    }
    const lines: Lines = {};
    for (const [at, [key, text]] of [...verses].entries()) {
      const line = said.lines[at]!;
      if (line !== "" && line.toLowerCase() !== text.toLowerCase()) lines[key] = line;
    }
    return this.keep(target, lines);
  }

  private keep(target: string, lines: Lines): Answer {
    // Withdrawn while it was being made: it is not kept, and not given.
    if (this.kv.get("withdrawn")) return { lines: {}, counts: true };
    this.kv.delete(`failed:${target}`);
    this.kv.put(`kept:${target}`, { version: VERSION, lines });
    return { lines, counts: true };
  }

  /** Nobody asks the model for them again for `seconds`. */
  private rest(target: string, seconds: number, rejected: number, counts: boolean): Answer {
    if (this.kv.get("withdrawn")) return { lines: {}, counts };
    this.kv.put(`failed:${target}`, { version: VERSION, rejected, until: Date.now() + seconds * 1_000 } satisfies Failed);
    return { later: seconds, counts };
  }

  /** Somebody with a right to the lyrics asked for it: what is kept goes, and they are never translated again. */
  withdraw(): void {
    for (const [key] of [...this.kv.list()]) this.kv.delete(key);
    this.kv.put("withdrawn", true);
  }
}
