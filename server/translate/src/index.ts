// Linea's translations. The app says which lyrics and into what language (`contract.ts`); the server finds them, has them
// translated once and keeps that for everyone. Nothing is kept or logged of who asks.
import { type Answered, isId, isSource, MAX_REQUEST_BYTES, readRequest } from "./contract";
import { readCapped } from "./sources";

export { Gate } from "./gate";
export { Lyrics } from "./lyrics";

const reply = (status: number, body: Answered | null = null, headers: Record<string, string> = {}) =>
  new Response(body && JSON.stringify(body), { status, headers: { "Cache-Control": "no-store", ...(body && { "Content-Type": "application/json" }), ...headers } });
const later = (status: 429 | 503, seconds: number) => reply(status, null, { "Retry-After": String(seconds) });

/** Whose connection it is, to count its requests: an address, or, of IPv6, the network that one customer is given. */
export function connectionOf(address: string | null): string {
  if (address === null || !address.includes(":")) return address ?? "";
  const [head = "", tail = ""] = address.split("::");
  const [first, last] = [head, tail].map((part) => part.split(":").filter((group) => group !== "")) as [string[], string[]];
  const groups = [...first, ...Array<string>(Math.max(0, 8 - first.length - last.length)).fill("0"), ...last];
  return groups.slice(0, 4).map((group) => Number.parseInt(group, 16).toString(16)).join(":");
}

async function translation(request: Request, env: Env, ctx: ExecutionContext): Promise<Response> {
  // A page of the web may only send this with a leave (CORS) that nobody gives it: no visitor of one asks without knowing.
  if (!/^application\/json\b/i.test(request.headers.get("Content-Type") ?? "")) return reply(415);
  const connection = connectionOf(request.headers.get("CF-Connecting-IP"));
  if (!(await env.REQUESTS.limit({ key: connection })).success) return later(429, 60);
  const asked = readRequest((await readCapped(request.body, MAX_REQUEST_BYTES)) ?? "");
  if (asked === null) return reply(400);
  const { source, id, target } = asked;
  const lyrics = env.LYRICS.getByName(`${source}:${id}`);
  // What is kept is anyone's, whatever was spent and whoever asks: it comes before every limit but the first.
  const kept = await lyrics.kept(target);
  if (kept?.current) return reply(200, { lines: kept.lines });
  const wait = await env.GATE.getByName("gate").admit(connection);
  if (wait > 0) return kept ? reply(200, { lines: kept.lines }) : later(429, wait);
  const made = lyrics.translate(source, id, target);
  // Who skips the song leaves in the middle: it is made all the same, and there the next time.
  ctx.waitUntil(made.then(() => {}, () => {}));
  const answer = await made;
  if ("lines" in answer) return reply(200, { lines: answer.lines });
  return kept ? reply(200, { lines: kept.lines }) : later(503, answer.later);
}

/** `DELETE /v1/translations/{source}/{id}`, with the owner's token. */
async function withdrawal(request: Request, env: Env, source: string, id: number): Promise<Response> {
  const hash = (text: string) => crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  const [given, own] = await Promise.all([hash(request.headers.get("Authorization") ?? ""), hash(`Bearer ${env.ADMIN_TOKEN}`)]);
  if (!env.ADMIN_TOKEN || !crypto.subtle.timingSafeEqual(given, own)) return reply(401);
  if (!isSource(source) || !isId(id)) return reply(404);
  await env.LYRICS.getByName(`${source}:${id}`).withdraw();
  return reply(204);
}

export default {
  async fetch(request, env, ctx): Promise<Response> {
    const { pathname } = new URL(request.url);
    try {
      if (pathname === "/v1/translate") return request.method === "POST" ? await translation(request, env, ctx) : reply(405);
      const [, source, id] = /^\/v1\/translations\/([a-z]+)\/(\d+)$/.exec(pathname) ?? [];
      if (source && id && request.method === "DELETE") return await withdrawal(request, env, source, Number(id));
      return reply(404);
    } catch {
      return later(503, 60);
    }
  },
} satisfies ExportedHandler<Env>;
