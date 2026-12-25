// Where the gate's probe (probe-ext/) posts: the production bridge's rules on the origin, and a record of what came.
import { appendFileSync } from "node:fs";
import { join } from "node:path";
import { idOf } from "./harness";

export const PROBE_DIR = join(import.meta.dir, "probe-ext");
const PORT = 17930;

/** One measure of the gate's: a line on the output, and of LINEA_GATE_OUT. */
export function record(kind: string, fields: object): void {
  const line = JSON.stringify({ kind, os: process.platform, ...fields });
  console.log(line);
  if (process.env.LINEA_GATE_OUT) appendFileSync(process.env.LINEA_GATE_OUT, `${line}\n`);
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}
export interface Geometry {
  screenX: number;
  screenY: number;
  outerWidth: number;
  outerHeight: number;
  innerWidth: number;
  innerHeight: number;
  devicePixelRatio: number;
  video: Rect | null;
}
type Names = { title: string; artist: string } | null;
export interface ProbeReport {
  path: string;
  atMs: number;
  /** Of the page it is from. */
  loadedAtMs: number;
  session: Names;
  page: {
    session: Names;
    /** The player's `playabilityStatus`: `LOGIN_REQUIRED` is YouTube asking whether this is a robot. */
    status: string | null;
    adState: number | null;
    videoData: { id: string | null; title: string | null; author: string | null } | null;
    details: { id: string | null; title: string | null; author: string | null; seconds: number | null } | null;
  } | null;
  ad: boolean | null;
  video: { positionMs: number; durationMs: number | null; playing: boolean; rate: number } | null;
  focused: boolean;
  visible: boolean;
  fullscreen: boolean;
  geometry: Geometry;
  tabId: number | null;
}
export interface Asked {
  method: string;
  origin: string | null;
  privateNetwork: string | null;
}

export interface GateServer {
  asked: Asked[];
  latest: () => ProbeReport | null;
  /** The first report from now on that `wanted` takes. */
  until: (what: string, wanted: (report: ProbeReport) => boolean, timeoutMs?: number) => Promise<ProbeReport>;
  stop: () => void;
}

export function startGateServer(onReport: (report: ProbeReport) => void = () => {}): GateServer {
  const origin = `chrome-extension://${idOf(PROBE_DIR)}`;
  const asked: Asked[] = [];
  let last: ProbeReport | null = null;
  const server = Bun.serve({
    port: PORT,
    hostname: "127.0.0.1",
    async fetch(req) {
      asked.push({ method: req.method, origin: req.headers.get("origin"), privateNetwork: req.headers.get("access-control-request-private-network") });
      if (req.headers.get("origin") !== origin) return new Response(null, { status: 403 });
      const cors = { "Access-Control-Allow-Origin": origin, "Access-Control-Allow-Methods": "POST", "Access-Control-Allow-Headers": "content-type", "Access-Control-Allow-Private-Network": "true" };
      if (req.method === "OPTIONS") return new Response(null, { status: 204, headers: cors });
      last = (await req.json()) as ProbeReport;
      onReport(last);
      return Response.json({ ok: true }, { headers: cors });
    },
  });
  return {
    asked,
    latest: () => last,
    until: async (what, wanted, timeoutMs = 15_000) => {
      const [since, deadline] = [Date.now(), Date.now() + timeoutMs];
      while (Date.now() < deadline) {
        if (last && last.atMs >= since && wanted(last)) return last;
        await Bun.sleep(30);
      }
      throw new Error(`no report in ${timeoutMs} ms where ${what}; the last: ${JSON.stringify(last)}`);
    },
    stop: () => void server.stop(true),
  };
}
