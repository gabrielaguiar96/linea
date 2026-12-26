import { cloudflareTest } from "@cloudflare/vitest-plugin";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [
    cloudflareTest({
      wrangler: { configPath: "./wrangler.jsonc" },
      miniflare: { bindings: { ANTHROPIC_API_KEY: "a key of no account", ADMIN_TOKEN: "the owner's" } },
    }),
  ],
  // Not `*.test.ts`: those are `bun test`'s, which runs from the root and knows nothing of Workers.
  test: { include: ["tests/*.check.ts"] },
});
