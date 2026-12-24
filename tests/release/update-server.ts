// Where the update e2e's app looks for new versions: a folder with a `latest.json` and its package
// (scripts/release/build-update-fixture.sh), served from this machine. Which folder is the test's choice, at any moment.
import { existsSync, readFileSync } from "node:fs";
import { basename, join } from "node:path";

export interface UpdateServer {
  url: string;
  /** The package's requests so far. */
  packages(): number;
  /** From now on, that folder's. */
  serve(folder: string): void;
  stop(): void;
}

/** `slowMs`: how long the package takes, in ten pieces, so that a test can look at the app while it comes. */
export function startUpdateServer(port: number, first: string, slowMs = 0): UpdateServer {
  let folder = first;
  let packages = 0;
  const server = Bun.serve({
    port,
    hostname: "127.0.0.1",
    idleTimeout: 60,
    fetch(request) {
      const name = basename(new URL(request.url).pathname);
      const path = join(folder, name);
      if (!name || !existsSync(path)) return new Response("not found", { status: 404 });
      const bytes = readFileSync(path);
      if (name === "latest.json") return new Response(bytes, { headers: { "Content-Type": "application/json" } });
      packages += 1;
      const piece = Math.ceil(bytes.length / 10);
      let sent = 0;
      const body = new ReadableStream({
        async pull(controller) {
          if (sent > 0) await Bun.sleep(slowMs / 10);
          controller.enqueue(bytes.subarray(sent, sent + piece));
          sent += piece;
          if (sent >= bytes.length) controller.close();
        },
      });
      return new Response(body, { headers: { "Content-Type": "application/octet-stream", "Content-Length": String(bytes.length) } });
    },
  });
  return {
    url: `http://127.0.0.1:${server.port}/latest.json`,
    packages: () => packages,
    serve: (next) => {
      folder = next;
    },
    stop: () => void server.stop(true),
  };
}
