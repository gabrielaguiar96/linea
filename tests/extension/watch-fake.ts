// A local YouTube for the extension: `https://www.youtube.com/watch?v=<id>` with a player whose video is a flat magenta
// rectangle that plays a tone. Chrome reaches it by its flags alone (harness.ts), under YouTube's own name, so the
// extension under test is the one that ships.
import { createHash, X509Certificate } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { toneWav, waveAnswer } from "../media/tone-server";

export interface WatchOptions {
  title?: string;
  artist?: string;
  /** The video's size, in CSS pixels. */
  width?: number;
  height?: number;
  /** An ad comes first, this long (15 s at most). */
  adMs?: number;
  /** The video plays with no sound, as a tab the system's player does not show. */
  muted?: boolean;
}

export interface WatchFake {
  port: number;
  /** Its certificate's key, for `--ignore-certificate-errors-spki-list`. */
  spki: string;
  url: (id: string, options?: WatchOptions, host?: "www" | "music") => string;
  stop: () => void;
}

/** A certificate nobody trusts, made for this run. */
function certificate(): { key: string; cert: string } {
  const dir = mkdtempSync(join(tmpdir(), "linea-watch-"));
  try {
    const [key, cert] = [join(dir, "key.pem"), join(dir, "cert.pem")];
    const made = Bun.spawnSync(
      ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=www.youtube.com", "-addext", "subjectAltName=DNS:www.youtube.com,DNS:music.youtube.com", "-keyout", key, "-out", cert],
      // Git's shell on Windows would take the subject for a path.
      { env: { ...process.env, MSYS_NO_PATHCONV: "1" }, stderr: "pipe" },
    );
    if (made.exitCode !== 0) throw new Error(`openssl made no certificate: ${made.stderr.toString()}`);
    return { key: readFileSync(key, "utf8"), cert: readFileSync(cert, "utf8") };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/** Runs in the page: YouTube's player as the extension meets it, and `fake` for the test to steer it. */
function player(): void {
  const element = document.getElementById("movie_player") as HTMLElement & Record<string, unknown>;
  const video = document.querySelector("video")!;
  const state = { id: "", title: "", artist: "" };
  const details = () => ({ videoDetails: { videoId: state.id, title: state.title, author: state.artist, lengthSeconds: "240" } });
  element.getVideoData = () => ({ video_id: state.id, title: state.title, author: state.artist });
  element.getPlayerResponse = details;
  let onAir = false;
  const say = () => {
    const { title, artist } = onAir ? { title: "An ad", artist: "An advertiser" } : state;
    navigator.mediaSession.metadata = new MediaMetadata({ title, artist });
  };
  const read = () => {
    const query = new URLSearchParams(location.search);
    Object.assign(state, { id: query.get("v") ?? "", title: query.get("title") ?? "", artist: query.get("artist") ?? "" });
    video.muted = query.has("muted");
    resize(Number(query.get("w") ?? 640), Number(query.get("h") ?? 360));
    return Number(query.get("ad") ?? 0);
  };
  const resize = (width: number, height: number) => {
    video.style.width = `${width}px`;
    video.style.height = `${height}px`;
  };
  const show = (src: string, atS: number) => {
    video.src = src;
    video.currentTime = atS;
    say();
    void video.play();
  };
  // As measured (docs/spikes/extension-gate.md, Step 5): the ad takes the media, its length and the session's names, and the
  // player's own word is the video's all along.
  const ad = (ms: number) => {
    const at = onAir ? 0 : video.currentTime;
    onAir = true;
    element.classList.add("ad-showing");
    show("/ad.wav", 0);
    setTimeout(() => {
      onAir = false;
      element.classList.remove("ad-showing");
      show("/tone.wav", at);
    }, ms);
  };
  Object.assign(window, {
    ytInitialPlayerResponse: undefined,
    fake: {
      ad,
      resize,
      /** To another video with no page load, as YouTube does: the session keeps the old title for `lateMs`. */
      navigate: (url: string, lateMs = 0) => {
        history.pushState(null, "", url);
        read();
        video.currentTime = 0;
        document.dispatchEvent(new Event("yt-navigate-finish"));
        setTimeout(say, lateMs);
      },
    },
  });
  const adMs = read();
  Object.assign(window, { ytInitialPlayerResponse: details() });
  if (adMs > 0) return ad(adMs);
  say();
  void video.play();
}

const PAGE = `<!doctype html><html><head><meta charset="utf-8"><title>YouTube</title><link rel="icon" href="data:,"><style>
body { margin: 0; background: #fff; }
#movie_player { position: absolute; left: 24px; top: 56px; }
video { display: block; background: #f0f; }
</style></head><body><div id="movie_player" class="html5-video-player ytp-autohide"><video src="/tone.wav" loop></video></div>
<script>(${player})();</script></body></html>`;

export function startWatchFake(): WatchFake {
  const tls = certificate();
  const [wav, adWav] = [toneWav(240), toneWav(15)];
  const server = Bun.serve({
    port: 0,
    hostname: "127.0.0.1",
    tls,
    fetch(req) {
      const { pathname } = new URL(req.url);
      if (pathname === "/tone.wav") return waveAnswer(req, wav);
      if (pathname === "/ad.wav") return waveAnswer(req, adWav);
      if (pathname === "/watch") return new Response(PAGE, { headers: { "Content-Type": "text/html" } });
      return new Response(null, { status: 404 });
    },
  });
  const key = new X509Certificate(tls.cert).publicKey.export({ type: "spki", format: "der" });
  return {
    port: server.port!,
    spki: createHash("sha256").update(key).digest("base64"),
    url: (id, { title = "the cure", artist = "Olivia Rodrigo", width = 640, height = 360, adMs = 0, muted = false } = {}, host = "www") =>
      `https://${host}.youtube.com/watch?${new URLSearchParams({ v: id, title, artist, w: `${width}`, h: `${height}`, ad: `${adMs}`, ...(muted ? { muted: "" } : {}) })}`,
    stop: () => void server.stop(true),
  };
}
