// One song's lyrics, by their number in a catalog: their translation, made once and kept for everyone. It never knows who asks.
import { DurableObject } from "cloudflare:workers";
import type { Answered, Source } from "./contract";
import { fits, mostCost, translate, VERSION } from "./model";
import { find } from "./sources";
import { versesOf } from "./verses";

/** Of one version of the request: after these, the lyrics stay with what they had, if anything, and nobody pays for them again. */
const MOST_REJECTED = 2;
const ASK_AGAIN_S = 60;

type Lines = Answered["lines"];
export type Answer = { lines: Lines } | { later: number };

export class Lyrics extends DurableObject<Env> {
  /** The one being made, by its target: whoever asks meanwhile waits for the same one. */
  private readonly making = new Map<string, Promise<Answer>>();

  private get kv() {
    return this.ctx.storage.kv;
  }

  /** What is kept, if anything; `current`: made by the request of today. */
  kept(target: string): { lines: Lines; current: boolean } | null {
    if (this.kv.get("withdrawn")) return { lines: {}, current: true };
    const kept = this.kv.get<{ version: number; lines: Lines }>(`kept:${target}`);
    return kept ? { lines: kept.lines, current: kept.version === VERSION } : null;
  }

  /** The translation, made now if there is none. It goes on, and is kept, even if whoever asked is gone. */
  translate(source: Source, id: number, target: string): Promise<Answer> {
    const under_way = this.making.get(target);
    if (under_way) return under_way;
    const made = this.make(source, id, target)
      .catch((): Answer => ({ later: ASK_AGAIN_S }))
      .finally(() => this.making.delete(target));
    this.making.set(target, made);
    this.ctx.waitUntil(made);
    return made;
  }

  private async make(source: Source, id: number, target: string): Promise<Answer> {
    const kept = this.kept(target);
    if (kept?.current) return { lines: kept.lines };
    const gate = this.env.GATE.getByName("gate");
    const wait = await gate.waitFor(source);
    if (wait > 0) return { later: wait };
    const found = await find(source, id);
    if ("later" in found) {
      if (found.busy) await gate.leaveAlone(source, found.later);
      return { later: found.later };
    }
    const verses = "none" in found ? new Map<string, string>() : await versesOf(found.lyrics);
    const texts = [...verses.values()];
    // Not kept: it would be a thing kept for each number anybody sends.
    if (texts.length === 0) return { lines: {} };
    if (!fits(texts)) return this.keep(target, {});

    const reserved = await gate.reserve(mostCost(texts, target));
    if ("later" in reserved) return reserved;
    const said = await translate(texts, target, this.env.ANTHROPIC_API_KEY);
    if (said.cost !== null) await gate.settle(reserved.id, said.cost);
    if ("later" in said) return { later: said.later };
    if ("other" in said) return this.keep(target, {});
    if ("rejected" in said) {
      const before = this.kv.get<{ version: number; times: number }>(`rejected:${target}`);
      const times = (before?.version === VERSION ? before.times : 0) + 1;
      if (times >= MOST_REJECTED) return this.keep(target, kept?.lines ?? {});
      this.kv.put(`rejected:${target}`, { version: VERSION, times });
      return { later: ASK_AGAIN_S };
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
    if (this.kv.get("withdrawn")) return { lines: {} };
    this.kv.delete(`rejected:${target}`);
    this.kv.put(`kept:${target}`, { version: VERSION, lines });
    return { lines };
  }

  /** Somebody with a right to the lyrics asked for it: what is kept goes, and they are never translated again. */
  withdraw(): void {
    for (const [key] of [...this.kv.list()]) this.kv.delete(key);
    this.kv.put("withdrawn", true);
  }
}
