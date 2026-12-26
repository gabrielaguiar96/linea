/** What `wrangler.jsonc` binds, and the two secrets. */
interface Env {
  LYRICS: DurableObjectNamespace<import("./lyrics").Lyrics>;
  GATE: DurableObjectNamespace<import("./gate").Gate>;
  REQUESTS: RateLimit;
  ANTHROPIC_API_KEY: string;
  ADMIN_TOKEN: string;
}
declare namespace Cloudflare {
  interface Env extends globalThis.Env {}
  interface GlobalProps {
    mainModule: typeof import("./index");
  }
}
