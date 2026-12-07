// Origem: lyric-overlay-plus 346c2e17:src/lib/lyricsPhase.test.ts
import { describe, expect, test } from "bun:test";
import {
  LOADING_BAR_GAP,
  LOADING_BAR_MAX_WIDTH,
  LOADING_BARS,
  LOADING_COLUMN_MAX_WIDTH,
  LOADING_PADDING_X,
  LOADING_SHIMMER_MS,
  LOADING_SHIMMER_TRAVEL,
  lyricsState,
  NO_LYRICS_COPY,
  NO_LYRICS_GLYPH_SIZE,
  RETRY_LABEL,
} from "./lyricsPhase";

/** Uma faixa tocando, sem letra na tela — o caso que a fase decide. */
const playing = { hasTrack: true, lineCount: 0 } as const;

describe("lyricsState", () => {
  test("resolving sem linhas: as barras com brilho", () => {
    expect(lyricsState({ ...playing, phase: "resolving" })).toEqual({ kind: "loading" });
  });

  test("none sem causa: o veredito da faixa (o default do Swift)", () => {
    expect(lyricsState({ ...playing, phase: "none" })).toEqual({
      kind: "noLyrics",
      cause: "track",
    });
  });

  test("none com estol: a causa atravessa", () => {
    expect(lyricsState({ ...playing, phase: "none", cause: "stalled" })).toEqual({
      kind: "noLyrics",
      cause: "stalled",
    });
  });

  test("found sem linhas não é 'sem letra' — é nada (Color.clear)", () => {
    // O cromo do player fica; só o painel da letra troca ("Reading B").
    expect(lyricsState({ ...playing, phase: "found" })).toEqual({ kind: "nothing" });
  });

  test("idle sem linhas: nada", () => {
    expect(lyricsState({ ...playing, phase: "idle" })).toEqual({ kind: "nothing" });
  });

  test("HAVENDO LINHAS, a letra vence a fase — inclusive um none atrasado", () => {
    // A defesa contra o "none" da faixa ANTERIOR apagando a letra boa da atual.
    expect(lyricsState({ hasTrack: true, lineCount: 3, phase: "none" })).toEqual({
      kind: "lyrics",
    });
    expect(lyricsState({ hasTrack: true, lineCount: 3, phase: "resolving" })).toEqual({
      kind: "lyrics",
    });
    expect(lyricsState({ hasTrack: true, lineCount: 42, phase: "found" })).toEqual({
      kind: "lyrics",
    });
  });

  test("sem faixa, nenhuma fase desenha nada", () => {
    // Sem faixa o painel de reprodução nem é montado no nativo — a tela é
    // outra (retomada / busca), e um "Sem letra disponível" ali seria mentira.
    expect(lyricsState({ hasTrack: false, lineCount: 0, phase: "none" })).toEqual({
      kind: "nothing",
    });
    expect(lyricsState({ hasTrack: false, lineCount: 0, phase: "resolving" })).toEqual({
      kind: "nothing",
    });
    expect(lyricsState({ hasTrack: false, lineCount: 0, phase: "idle" })).toEqual({
      kind: "nothing",
    });
  });

  test("linhas sem faixa (combinação que a ponte não produz): a letra ainda vence", () => {
    // Documenta a ordem escolhida: `lineCount` é testado antes de `hasTrack`,
    // como no Swift, onde `lyricLines.isEmpty` é a única condição do corpo.
    expect(lyricsState({ hasTrack: false, lineCount: 2, phase: "found" })).toEqual({
      kind: "lyrics",
    });
  });
});

describe("NO_LYRICS_COPY", () => {
  test("veredito da faixa: sem sublinha e sem botão", () => {
    expect(NO_LYRICS_COPY.track.title).toBe("Sem letra disponível");
    expect(NO_LYRICS_COPY.track.detail).toBe(null);
    expect(NO_LYRICS_COPY.track.retry).toBe(false);
    // O nome do símbolo SF do gêmeo, não uma chave de `icons.ts` (que é
    // gerado e não tem nenhum dos dois).
    expect(NO_LYRICS_COPY.track.icon).toBe("text.badge.xmark");
  });

  test("estol: cópia própria, sublinha e botão", () => {
    // Nada aqui pode virar afirmação sobre a faixa.
    expect(NO_LYRICS_COPY.stalled.title).toBe("A letra não carregou");
    expect(NO_LYRICS_COPY.stalled.detail).toBe("Verifique sua conexão");
    expect(NO_LYRICS_COPY.stalled.retry).toBe(true);
    expect(NO_LYRICS_COPY.stalled.icon).toBe("wifi.slash");
  });

  test("o glifo mede 30", () => {
    expect(NO_LYRICS_GLYPH_SIZE).toBe(30);
  });

  test("o botão é o mesmo de toda falha recuperável", () => {
    expect(RETRY_LABEL).toBe("Tentar de novo");
  });
});

describe("geometria do carregando", () => {
  test("três barras, a primeira mais alta", () => {
    expect(LOADING_BARS.length).toBe(3);
    expect(LOADING_BARS[0].height).toBe(34);
    expect(LOADING_BARS[1].height).toBe(22);
    expect(LOADING_BARS[2].height).toBe(22);
  });

  test("as larguras descem 0.92 → 0.78 → 0.65", () => {
    expect(LOADING_BARS[0].widthFactor).toBe(0.92);
    expect(LOADING_BARS[1].widthFactor).toBe(0.78);
    expect(LOADING_BARS[2].widthFactor).toBe(0.65);
  });

  test("o fator multiplica 500, não a janela", () => {
    expect(LOADING_BAR_MAX_WIDTH).toBe(500);
    expect(LOADING_BARS[0].widthFactor * LOADING_BAR_MAX_WIDTH).toBe(460);
  });

  test("enquadramento e espaçamento", () => {
    expect(LOADING_BAR_GAP).toBe(24);
    expect(LOADING_PADDING_X).toBe(20);
    expect(LOADING_COLUMN_MAX_WIDTH).toBe(972.8);
  });

  test("o brilho: ciclo de 1,2s e ±80 em torno do centro", () => {
    expect(LOADING_SHIMMER_MS).toBe(1200);
    expect(LOADING_SHIMMER_TRAVEL).toBe(80);
    // `phase * 160 - 80`: a amplitude total do offset do Swift.
    expect(LOADING_SHIMMER_TRAVEL * 2).toBe(160);
  });
});
