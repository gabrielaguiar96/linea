// A page that plays a tone (4 minutes unless told otherwise) with Media Session metadata: what the OS media APIs pick up
// from the browser. YouTube shows a bot check on CI machines, so the real-player tests use this.
// Origin: lyric-overlay-plus spikes/sync-gate/clock/local_media_server.mjs, plus title/artist from the
// query string and byte ranges (the browser needs them to seek).

const RATE = 8000;
const SECONDS = 240;

export function toneWav(seconds: number): Uint8Array<ArrayBuffer> {
  const samples = Math.round(RATE * seconds);
  const wav = new DataView(new ArrayBuffer(44 + samples * 2));
  const ascii = (offset: number, text: string) => [...text].forEach((c, i) => wav.setUint8(offset + i, c.charCodeAt(0)));
  ascii(0, "RIFF");
  wav.setUint32(4, 36 + samples * 2, true);
  ascii(8, "WAVEfmt ");
  wav.setUint32(16, 16, true);
  wav.setUint16(20, 1, true);
  wav.setUint16(22, 1, true);
  wav.setUint32(24, RATE, true);
  wav.setUint32(28, RATE * 2, true);
  wav.setUint16(32, 2, true);
  wav.setUint16(34, 16, true);
  ascii(36, "data");
  wav.setUint32(40, samples * 2, true);
  for (let i = 0; i < samples; i += 1) wav.setInt16(44 + i * 2, Math.round(3000 * Math.sin((2 * Math.PI * 440 * i) / RATE)), true);
  return new Uint8Array(wav.buffer);
}

/** `wav` as media: whole, or the bytes the browser asks for. */
export function waveAnswer(req: Request, wav: Uint8Array<ArrayBuffer>): Response {
  const range = /bytes=(\d+)-(\d*)/.exec(req.headers.get("range") ?? "");
  if (!range) return new Response(wav, { headers: { "Content-Type": "audio/wav", "Accept-Ranges": "bytes" } });
  const start = Number(range[1]);
  const end = range[2] ? Math.min(Number(range[2]), wav.length - 1) : wav.length - 1;
  return new Response(wav.slice(start, end + 1), {
    status: 206,
    headers: { "Content-Type": "audio/wav", "Accept-Ranges": "bytes", "Content-Range": `bytes ${start}-${end}/${wav.length}` },
  });
}

const page = (title: string, artist: string, album: string) => `<!doctype html><html><head><meta charset="utf-8"><title>Linea tone</title></head><body>
<audio id="a" src="/tone.wav" autoplay controls></audio>
<script>
navigator.mediaSession.metadata = new MediaMetadata(${JSON.stringify({ title, artist, album })});
document.getElementById("a").play().catch(() => {});
</script></body></html>`;

/** `seconds` is the tone's length, which is the track's duration the OS reports (240 s by default);
 *  `album` is what Media Session names (a browser playing YouTube names none: pass ""). */
export function startToneServer(options: { seconds?: number; album?: string } = {}): { url: (title: string, artist: string) => string; stop: () => void } {
  const wav = toneWav(options.seconds ?? SECONDS);
  const album = options.album ?? "Linea";
  const server = Bun.serve({
    port: 0,
    fetch(req) {
      const url = new URL(req.url);
      if (url.pathname !== "/tone.wav") {
        return new Response(page(url.searchParams.get("title") ?? "", url.searchParams.get("artist") ?? "", album), { headers: { "Content-Type": "text/html" } });
      }
      return waveAnswer(req, wav);
    },
  });
  return {
    url: (title, artist) => `http://127.0.0.1:${server.port}/?${new URLSearchParams({ title, artist })}`,
    stop: () => server.stop(true),
  };
}
