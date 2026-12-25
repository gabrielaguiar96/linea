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
const waiting: (() => void)[] = [];

function acquire(): Promise<void> {
  if (inFlight < MAX_IN_FLIGHT) {
    inFlight += 1;
    return Promise.resolve();
  }
  return new Promise((resolve) => waiting.push(resolve));
}

function release(): void {
  const next = waiting.shift();
  if (next) {
    next();
    return;
  }
  inFlight -= 1;
}

/** `null` quando não há capa ou o download falhou — nunca lança. */
export function artworkDataUrl(imageUrl: string | null | undefined): Promise<string | null> {
  if (!imageUrl) return Promise.resolve(null);
  // Já é `data:` (fixture do rig): não há o que baixar.
  if (imageUrl.startsWith("data:")) return Promise.resolve(imageUrl);
  // As capas do rig (`tests/fixtures/covers`, servidas pela galeria) já são a URL da própria imagem.
  // Só o prefixo exato conta: qualquer outro caminho de disco continua pelo comando.
  if (imageUrl.startsWith(RIG_COVERS)) return Promise.resolve(imageUrl);
  const hit = cache.get(imageUrl);
  if (hit) {
    cache.delete(imageUrl);
    cache.set(imageUrl, hit);
    return hit.pending;
  }
  const pending = acquire()
    .then(() => invoke<string | null>("artwork_data_url", { url: imageUrl }))
    .then((dataUrl) => {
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
    })
    .finally(release);
  cache.set(imageUrl, { pending, chars: 0 });
  return pending;
}
