// Origem: lyric-overlay-plus 346c2e17:src/lib/playhead.ts
/**
 * O relógio de reprodução da UI web.
 *
 * GÊMEO EM SWIFT: `LyricsPlaybackClock`, que o painel nativo alimenta por
 * display-link. O `media:session` chega a cada varredura, não a 60 Hz, então
 * usar `positionMs` cru faz a letra e o fio do scrubber andarem AOS SALTOS, no
 * ritmo da varredura. Aqui a posição é interpolada a partir do instante em que
 * o snapshot foi tirado.
 */

export type PlayheadInput = {
  /** `positionMs` do snapshot. `null` quando o provedor não reporta. */
  positionMs: number | null;
  /** `lastUpdatedAt` do snapshot, em ms de época. */
  lastUpdatedAt: number;
  /** `playbackState` — só `"playing"` avança. */
  playbackState: string;
  /** `playbackRate`; ausente vale 1. */
  playbackRate?: number | null;
  /** Duração, para não passar do fim. 0 = desconhecida (Apple Music HLS). */
  durationMs?: number;
};

/**
 * Onde a faixa está AGORA (`now` em ms de época).
 *
 * Pausado devolve a posição do snapshot sem avançar — foi o que o snapshot
 * mediu. Um `lastUpdatedAt` no futuro (relógios fora de sincronia) não pode
 * puxar a posição para trás, daí o piso em zero no delta.
 */
export function interpolatedPositionMs(input: PlayheadInput, now: number): number {
  const base = input.positionMs ?? 0;
  if (input.playbackState !== "playing") return base;
  const rate = input.playbackRate ?? 1;
  const elapsed = Math.max(0, now - input.lastUpdatedAt);
  const position = base + elapsed * rate;
  if (input.durationMs && input.durationMs > 0) {
    return Math.min(position, input.durationMs);
  }
  return position;
}

/**
 * Precisa perguntar ao backend qual é a linha ativa?
 *
 * Só quando a posição efetiva cruzou o começo da PRÓXIMA linha (ou voltou para
 * antes da atual, num seek para trás). Chamar a cada quadro seria IPC a 60 Hz;
 * não chamar nunca deixaria a letra parada. `calibrationOffsetMs` positivo =
 * letra adiantada, então sai da posição — a mesma conta de `active_line_id`.
 */
export function needsActiveLineCheck(
  lines: readonly { id: string; timestampMs?: number | null }[],
  currentLineId: string | null,
  positionMs: number,
  calibrationOffsetMs: number,
): boolean {
  if (lines.length === 0) return false;
  if (currentLineId === null) {
    // ANTES da primeira linha não HÁ linha ativa, e a política devolveria
    // `null` — perguntar de novo no quadro seguinte manda um IPC com o
    // documento inteiro 60 vezes por segundo durante toda a introdução (o
    // primeiro verso de "Self Control" só entra aos 17,3s).
    const first = lines[0].timestampMs ?? 0;
    return positionMs - calibrationOffsetMs >= first;
  }
  const index = lines.findIndex((line) => line.id === currentLineId);
  if (index < 0) return true;

  const effective = positionMs - calibrationOffsetMs;
  const current = lines[index].timestampMs ?? 0;
  if (effective < current) return true;
  const next = lines[index + 1];
  return next !== undefined && effective >= (next.timestampMs ?? 0);
}

/**
 * A janela em que a rolagem MANUAL do dono cala o auto-follow.
 *
 * GÊMEO: `FloatingLyricsPanel.autoFollowSuppressWindow` (4 s) e
 * `shouldAutoFollow` (:556-563).
 *
 * Sem ela, rolar a letra para trás para reler um verso era desfeito na próxima
 * troca de linha — a vista era puxada de volta e a rolagem do dono, destruída.
 * A janela EXPIRA de propósito: passada ela o auto-follow volta, senão a vista
 * ficaria presa fora da linha atual para sempre.
 */
export const AUTO_FOLLOW_SUPPRESS_MS = 4_000;

export function shouldAutoFollow(
  lastManualScrollAt: number | null,
  now: number,
  windowMs: number = AUTO_FOLLOW_SUPPRESS_MS,
): boolean {
  if (lastManualScrollAt === null) return true;
  return now - lastManualScrollAt >= windowMs;
}

/**
 * Por quanto tempo o selo "Sincronia aproximada" fica na tela.
 *
 * GÊMEO: `FloatingLyricsPanel` `.task(id:)` — 4 s e some. É informativo, e
 * ficava para sempre quando nenhuma fonte com tempo chegava (o dono pediu o
 * auto-hide em 2026-07-19). O relógio REARMA quando a faixa muda ou quando o
 * estado de "aproximado" muda, e é por isso que a identidade entra na chave.
 */
export const APPROXIMATE_CUE_MS = 4_000;
