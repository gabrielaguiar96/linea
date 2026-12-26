// The world outside the server, for its tests: LRCLIB, NetEase and the model, all made up, and every request that left.
import { vi } from "vitest";

export interface Line {
  n: number;
  text: string;
}
/** What the API is sent (`src/model.ts`). */
export interface ToModel {
  model: string;
  max_tokens: number;
  system: string;
  messages: { role: string; content: string }[];
  output_config: { effort: string; format: { type: string; schema: unknown } };
}
type Handler = (request: Request) => Response | Promise<Response>;

export const MODEL_URL = "https://api.anthropic.com/v1/messages";
export const lrclib = (id: number) => `https://lrclib.net/api/get/${id}`;
export const netease = (id: number) => `https://music.163.com/api/song/lyric?id=${id}&lv=-1&kv=-1&tv=-1`;

export const linesOf = (sent: ToModel) => (JSON.parse(sent.messages[0]!.content) as { lines: Line[] }).lines;

/** The API's answer, with `text` as what the model said. */
export function says(text: string, more: { stop_reason?: string; input_tokens?: number; output_tokens?: number } = {}): Response {
  const { stop_reason = "end_turn", input_tokens = 1_000, output_tokens = 1_000 } = more;
  const usage = { input_tokens, output_tokens, cache_creation_input_tokens: 0, cache_read_input_tokens: 0 };
  return Response.json({ id: "msg_1", type: "message", role: "assistant", model: "claude-haiku-5-5", content: [{ type: "text", text }], stop_reason, stop_sequence: null, usage });
}

/** A right answer: each line, "pt: " before it, in Latin letters. */
export const translated = (sent: ToModel, language = "ja") => JSON.stringify({ language, lines: linesOf(sent).map(({ n }) => ({ n, t: `linha ${n}` })) });

export class World {
  /** Every request that left the server, in order. */
  readonly left: Request[] = [];
  readonly toModel: ToModel[] = [];
  private readonly catalogs = new Map<string, Handler>();
  model: (sent: ToModel) => Response | Promise<Response> = (sent) => says(translated(sent));

  constructor() {
    vi.spyOn(globalThis, "fetch").mockImplementation(async (input, init) => {
      const request = new Request(input as RequestInfo, init as RequestInit);
      this.left.push(request.clone() as Request);
      if (request.url === MODEL_URL) {
        const sent = (await request.json()) as ToModel;
        this.toModel.push(sent);
        return this.model(sent);
      }
      const handler = this.catalogs.get(request.url);
      if (!handler) throw new Error(`nobody at ${request.url}`);
      return handler(request);
    });
  }

  handler(url: string): Handler {
    return this.catalogs.get(url)!;
  }

  at(url: string, handler: Handler) {
    this.catalogs.set(url, handler);
  }

  /** LRCLIB has `lines` by the number `id`, one each 4 s. */
  song(id: number, lines: string[]) {
    const syncedLyrics = lines.map((line, at) => `[${String(Math.floor(at / 15)).padStart(2, "0")}:${String((at * 4) % 60).padStart(2, "0")}.00] ${line}`).join("\n");
    this.at(lrclib(id), () => Response.json({ id, trackName: "a song", artistName: "Linea", instrumental: false, plainLyrics: lines.join("\n"), syncedLyrics }));
  }

  /** How many times a catalog was asked. */
  get fetches() {
    return this.left.filter((request) => request.url !== MODEL_URL).length;
  }
}

/** A promise and who fulfils it. */
export function later<T = void>() {
  let done!: (value: T) => void;
  const promise = new Promise<T>((resolve) => (done = resolve));
  return { promise, done };
}
