<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/LyricsStates.svelte -->
<script lang="ts">
  import { t } from "./i18n";
  import { type LyricsPhase, lyricsState, type NoLyricsCause } from "./lyricsPhase";
  import StateMessage from "./StateMessage.svelte";

  /**
   * Os estados da letra que NÃO são letra, dentro da coluna: hoje, só "procurando", o `StateMessage` do
   * redesenho (o anel de 22 px girando e "Procurando a letra…" em 19 px).
   *
   * O "sem letra", com as duas causas (a faixa não tem letra; a letra não carregou, com o "Tentar de
   * novo"), é da tela sem letra (`NoLyricsScreen`, spec 5.2 item 6): o `retrying` do núcleo vira a
   * superfície `nolyrics`, o mini-player, e não um estado dentro da coluna (spec 5.2 item 7).
   *
   * GÊMEO EM SWIFT:
   * - `floating-native/Sources/LineaFloating/FloatingLyricsPanel.swift`
   *   (`lyricsBody`, a escolha — portada em `lyricsPhase.ts`)
   *
   * Ocupa a MESMA região que a letra ocuparia (o painel entre a barra de cromo
   * e o rodapé), e desenha NADA quando há letra ou quando não há faixa: no
   * nativo esses ramos são `Color.clear` — o cromo do player fica, só o painel
   * troca ("Reading B").
   */

  let {
    phase,
    cause = "track",
    hasTrack,
    lineCount = 0,
  }: {
    phase: LyricsPhase;
    cause?: NoLyricsCause;
    hasTrack: boolean;
    /**
     * Quantas linhas estão na tela. HAVENDO LINHAS este componente some, e é
     * assim que um veredito "none" atrasado da faixa anterior não apaga a
     * letra boa da atual. Default 0 para o caso de o pai já ter feito o gate.
     */
    lineCount?: number;
  } = $props();

  const state = $derived(lyricsState({ phase, cause, lineCount, hasTrack }));
</script>

{#if state.kind === "loading"}
  <StateMessage spinner title={t("loadingLyrics")} size="lyric" />
{/if}
