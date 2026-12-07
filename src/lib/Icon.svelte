<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/Icon.svelte -->
<script lang="ts">
  import { ICON_VIEWBOX, ICONS, type IconName } from "./icons";

  /**
   * Um ícone do Phosphor.
   *
   * São formas PREENCHIDAS, não traços: o peso já está no desenho, então não há
   * `stroke-width` para acertar. Foi trocar isto que resolveu o "os ícones tão
   * ruins" — desenhá-los à mão em SVG custou três rodadas só na engrenagem e
   * ainda saía com o traço grosso e os cantos redondos demais.
   */
  let {
    name,
    size = 16,
    /** Alguns ícones só existem numa orientação (o retângulo é largo). */
    rotate = 0,
  }: { name: IconName; size?: number; rotate?: number } = $props();
</script>

<svg
  viewBox={ICON_VIEWBOX}
  width={size}
  height={size}
  aria-hidden="true"
  style:transform={rotate ? `rotate(${rotate}deg)` : undefined}
>
  <path d={ICONS[name]} />
</svg>

<style>
  svg {
    display: block;
    flex: none;
    fill: currentColor;
  }
</style>
