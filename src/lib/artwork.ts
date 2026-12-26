// Origem: lyric-overlay-plus 346c2e17:src/lib/artwork.ts (o comando agora recebe `url`)
import { invoke } from "@tauri-apps/api/core";

/**
 * Capas como `data:`, com cache em memória e um limite de simultâneas.
 *
 * A CSP é `img-src 'self' data:` — uma URL externa numa `<img>` falha CALADA.
 * `artwork_data_url` (Rust) baixa, sniffa o tipo e guarda em disco.
 *
 * Duas razões para este módulo existir em vez de cada linha invocar direto:
 * abrir a fila mostra dezenas de linhas de uma vez, e sem cache uma reabertura
 * refaz tudo (o painel nativo tem o `ArtworkThumbCache` pela mesma razão);
 * e sem limite as dezenas viram dezenas de downloads simultâneos no primeiro
 * quadro. O nativo resolve isso com `prefetchArtworkForQueue`, que roda antes
 * de a lista aparecer — aqui a lista pede, então o freio fica no pedido.
 */

/** O prefixo das capas do rig, `COVERS` em `fixtures.ts`. */
const RIG_COVERS = "/fixture-covers/";

/** Per URL, the least lately asked for first; `chars` is 0 until it has come. */
const cache = new Map<string, { pending: Promise<string | null>; chars: number }>();

/** How much of them is kept, in characters: a Home of a hundred and more covers, with a queue's thumbnails, so going back
 *  to it asks for none again. Whoever shows one holds it by itself, and one let go is asked for again (a cover, from the disk). */
export const KEPT_CHARS = 12_000_000;
let kept = 0;

export function keptArtwork(): number {
  return kept;
}

function forget(imageUrl: string): void {
  kept -= cache.get(imageUrl)?.chars ?? 0;
  cache.delete(imageUrl);
}

/** It came: the ones asked for longest ago give it their place. */
function keep(imageUrl: string, chars: number): void {
  const entry = cache.get(imageUrl);
  if (!entry) return;
  entry.chars = chars;
  kept += chars;
  for (const [oldest, { chars }] of cache) {
    if (kept <= KEPT_CHARS) break;
    if (chars > 0) forget(oldest);
  }
}

const MAX_IN_FLIGHT = 6;
let inFlight = 0;
/** What waits for its turn, by URL, the first to ask first: how it goes, how it gives up, and how many still want it. */
const waiting = new Map<string, { go: () => void; drop: () => void; wanted: number }>();

/** Its turn: at once for the song that plays (`now`), above the limit if need be; `false` if everybody gave up on it. */
function turn(imageUrl: string, now: boolean): Promise<boolean> {
  if (now || inFlight < MAX_IN_FLIGHT) {
    inFlight += 1;
    return Promise.resolve(true);
  }
  return new Promise((resolve) => {
    const leave = (goes: boolean) => () => {
      waiting.delete(imageUrl);
      if (goes) inFlight += 1;
      resolve(goes);
    };
    waiting.set(imageUrl, { go: leave(true), drop: leave(false), wanted: 0 });
  });
}

function release(): void {
  inFlight -= 1;
  if (inFlight < MAX_IN_FLIGHT) waiting.values().next().value?.go();
}

/**
 * Gives `land` the picture at `imageUrl` (`null`: there is none, or it did not come), unless the function it returns is
 * called before. One nobody waits for any more, as a list's that was left, is not downloaded. `now`: the picture of the
 * song that plays, which waits for no other.
 */
export function artworkFor(imageUrl: string | null | undefined, land: (dataUrl: string | null) => void, now = false): () => void {
  let wants = true;
  const pending = ask(imageUrl, now);
  const place = waiting.get(imageUrl ?? "");
  if (place) place.wanted += 1;
  void pending.then((dataUrl) => {
    if (wants) land(dataUrl);
  });
  return () => {
    if (!wants) return;
    wants = false;
    if (!place || waiting.get(imageUrl ?? "") !== place) return;
    place.wanted -= 1;
    if (place.wanted > 0) return;
    // Forgotten at once: asked for again in the same breath, it is asked for anew.
    forget(imageUrl!);
    place.drop();
  };
}

/** `null` quando não há capa ou o download falhou — nunca lança. */
export function artworkDataUrl(imageUrl: string | null | undefined): Promise<string | null> {
  const pending = ask(imageUrl, false);
  const place = waiting.get(imageUrl ?? "");
  // Whoever asks this way never gives up on it.
  if (place) place.wanted += 1;
  return pending;
}

function ask(imageUrl: string | null | undefined, now: boolean): Promise<string | null> {
  if (!imageUrl) return Promise.resolve(null);
  // Já é `data:` (fixture do rig): não há o que baixar.
  if (imageUrl.startsWith("data:")) return Promise.resolve(imageUrl);
  // As capas do rig (`tests/fixtures/covers`, servidas pela galeria) já são a URL da própria imagem.
  // Só o prefixo exato conta: qualquer outro caminho de disco continua pelo comando.
  if (imageUrl.startsWith(RIG_COVERS)) return Promise.resolve(imageUrl);
  const hit = cache.get(imageUrl);
  if (hit) {
    if (now) waiting.get(imageUrl)?.go();
    cache.delete(imageUrl);
    cache.set(imageUrl, hit);
    return hit.pending;
  }
  const pending = turn(imageUrl, now)
    .then(async (goes) => {
      if (!goes) return null;
      const dataUrl = await invoke<string | null>("artwork_data_url", { url: imageUrl }).finally(release);
      // The command answers null on a failed download: forget it, so the next ask tries again.
      if (dataUrl) keep(imageUrl, dataUrl.length);
      else forget(imageUrl);
      return dataUrl ?? null;
    })
    .catch(() => {
      // Uma capa que não baixa não pode ficar cravada como falha para sempre:
      // a próxima abertura tenta de novo.
      forget(imageUrl);
      return null;
    });
  cache.set(imageUrl, { pending, chars: 0 });
  return pending;
}
