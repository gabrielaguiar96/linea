// The one door to all that costs: the money of the month, how many new songs a connection may ask for, and the waits that
// the catalogs and the model ask for. One object for everyone, so that no two requests see the same money.
import { DurableObject } from "cloudflare:workers";
import type { Source } from "./contract";

/** US$ 10 a month, in nano-dollars. */
export const MONTHLY = 10 * 1_000_000_000;
/** With less than this left, a cent, the month is spent: no catalog is asked for lyrics that could not be paid for. */
const LEAST = 10_000_000;

const monthOf = (at: Date) => at.toISOString().slice(0, 7);
const secondsUntil = (then: number) => Math.max(1, Math.ceil((then - Date.now()) / 1_000));
const untilNextMonth = (now: Date) => secondsUntil(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + 1));

export class Gate extends DurableObject<Env> {
  /** How many new songs each connection asked for today. In memory alone and never written, by a hash that nobody can make
   *  again: its salt is of this object's life. Forgotten each day, or as the object goes. */
  private today = { day: "", salt: "", asked: new Map<string, number>() };

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.storage.sql.exec("CREATE TABLE IF NOT EXISTS months (month TEXT PRIMARY KEY, spent INTEGER NOT NULL)");
    ctx.storage.sql.exec("CREATE TABLE IF NOT EXISTS reserved (id INTEGER PRIMARY KEY AUTOINCREMENT, month TEXT NOT NULL, amount INTEGER NOT NULL)");
  }

  /** Whose count is `connection`'s today. */
  private async counted(connection: string): Promise<string> {
    const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(this.today.salt + connection));
    return String.fromCharCode(...new Uint8Array(digest));
  }

  /** Counts one more new song of `connection`, on the day given, or says in how many seconds it may ask for one. It is not
   *  told which song. */
  async admit(connection: string): Promise<{ day: string } | { later: number }> {
    const day = new Date().toISOString().slice(0, 10);
    if (this.today.day !== day) this.today = { day, salt: crypto.randomUUID(), asked: new Map() };
    const today = this.today;
    const who = await this.counted(connection);
    // Nothing waits from here on, so two requests at once are two songs.
    const asked = today.asked.get(who) ?? 0;
    // Said so that a limit that is no number lets nobody in, instead of everybody.
    if (!(asked < this.env.NEW_SONGS_A_DAY)) return { later: secondsUntil(Date.parse(day) + 86_400_000) };
    today.asked.set(who, asked + 1);
    return { day };
  }

  /** The song that `admit` counted on `day` came to nothing, and cost nothing: it is as if it had not been asked for. */
  async giveBack(connection: string, day: string): Promise<void> {
    if (this.today.day !== day) return;
    const today = this.today;
    const who = await this.counted(connection);
    const asked = today.asked.get(who) ?? 0;
    if (asked > 1) today.asked.set(who, asked - 1);
    else today.asked.delete(who);
  }

  /** Sets `most` aside of this month's money, or says in how many seconds there is more. No other request runs in between. */
  reserve(most: number): { id: number } | { later: number } {
    const now = new Date();
    const month = monthOf(now);
    if (this.spentIn(month) + most > MONTHLY) return { later: untilNextMonth(now) };
    this.add(month, most);
    const { id } = this.ctx.storage.sql.exec<{ id: number }>("INSERT INTO reserved (month, amount) VALUES (?, ?) RETURNING id", month, most).one();
    return { id };
  }

  /** What the reservation `id` came to, in the month it was made. Once: a second time changes nothing. One that is never
   *  settled stays as spent. */
  settle(id: number, cost: number): void {
    const [made] = this.ctx.storage.sql.exec<{ month: string; amount: number }>("DELETE FROM reserved WHERE id = ? RETURNING month, amount", id).toArray();
    if (made) this.add(made.month, cost - made.amount);
  }

  spentIn(month: string): number {
    return this.ctx.storage.sql.exec<{ spent: number }>("SELECT spent FROM months WHERE month = ?", month).toArray()[0]?.spent ?? 0;
  }

  private add(month: string, amount: number) {
    this.ctx.storage.sql.exec("INSERT INTO months (month, spent) VALUES (?1, ?2) ON CONFLICT (month) DO UPDATE SET spent = spent + ?2", month, amount);
  }

  /** The seconds until new lyrics may be asked of `source`: until there is money, or for as long as it, or the model, is to be left alone. */
  waitFor(source: Source): number {
    const now = new Date();
    if (this.spentIn(monthOf(now)) + LEAST > MONTHLY) return untilNextMonth(now);
    const until = Math.max(...[source, "model"].map((whose) => this.ctx.storage.kv.get<number>(`wait:${whose}`) ?? 0));
    return until > Date.now() ? secondsUntil(until) : 0;
  }

  leaveAlone(whose: Source | "model", seconds: number): void {
    this.ctx.storage.kv.put(`wait:${whose}`, Date.now() + seconds * 1_000);
  }
}
