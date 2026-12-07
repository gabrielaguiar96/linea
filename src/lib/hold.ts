// Origem: lyric-overlay-plus 346c2e17:src/lib/hold.ts
/**
 * As RETENÇÕES contra o poll: por quantas varreduras o valor otimista do dono
 * ganha do que o player ainda reporta.
 *
 * GÊMEOS EM SWIFT: `FloatingHostViewModel.notePlayPause`/`consumePlayingHold`
 * (:2321-2337) e `noteSeek`/`consumeSeekHold` (:2274-2289).
 *
 * Por que existe: o player reporta o estado ANTIGO por um instante depois de
 * um comando. Sem retenção, o ícone ▶/⏸ pisca de volta e o fio "volta atrás"
 * ao soltar — o defeito que o comentário do gêmeo nomeia como "thumb jumps on
 * release". As duas se soltam CEDO no momento em que uma varredura concorda:
 * segurar até o fim seria teimosia, não estabilidade.
 */

/** Cinco varreduras, como o gêmeo. A 500 ms cada, ~2,5 s de teto. */
export const HOLD_SCANS = 5;

/** Tolerância do seek: o player raramente cai no milissegundo pedido. */
export const SEEK_TOLERANCE_MS = 1500;

export interface Hold<T> {
  target: T;
  remaining: number;
}

export function armHold<T>(target: T, scans: number = HOLD_SCANS): Hold<T> {
  return { target, remaining: scans };
}

/**
 * Aplica a leitura do poll?
 *
 * Devolve a retenção ATUALIZADA junto da decisão, em vez de mutar: o estado
 * vive no componente, e uma função pura é o que se consegue testar.
 *
 * `combina` decide o que é "concordar" — igualdade para o play/pause, distância
 * dentro da tolerância para o seek.
 */
export function consumeHold<T>(
  hold: Hold<T> | null,
  polled: T,
  combina: (polled: T, target: T) => boolean = (a, b) => a === b,
): { hold: Hold<T> | null; apply: boolean } {
  if (hold === null || hold.remaining <= 0) return { hold: null, apply: true };
  if (combina(polled, hold.target)) return { hold: null, apply: true };
  const remaining = hold.remaining - 1;
  // Esgotou: o comando não chegou ao player (ou foi recusado). Voltar a obedecer
  // o poll é a saída honesta — travar no otimismo mentiria para sempre.
  if (remaining <= 0) return { hold: null, apply: true };
  return { hold: { target: hold.target, remaining }, apply: false };
}

/** `combina` do seek: perto o bastante conta como chegou. */
export function seekArrived(polledMs: number, targetMs: number): boolean {
  return Math.abs(polledMs - targetMs) <= SEEK_TOLERANCE_MS;
}
