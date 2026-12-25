<script lang="ts">
  import { TOP_BAR } from "./look";
  import { STROKE_ICONS, STROKE_VIEWBOX } from "./strokeIcons";

  /**
   * A stroke icon of the top bar (`strokeIcons.ts`): drawn in the text colour, `TOP_BAR.stroke` wide,
   * never filled. `contrast` marks it for the gallery's measurement (`data-contrast`), on the `svg`
   * itself: the measurement reads an icon by its own box and stroke, never by its button's.
   * `strokePx` is the stroke on screen for a large glyph (the empty cover's note); without it the stroke
   * is `TOP_BAR.stroke` of the 16 px box, and grows with `size`.
   */
  let {
    name,
    size = TOP_BAR.icon,
    contrast = undefined,
    strokePx = undefined,
  }: { name: keyof typeof STROKE_ICONS; size?: number; contrast?: "control" | "inactive"; strokePx?: number } = $props();

  const box = Number(STROKE_VIEWBOX.split(" ")[2]);
  const stroke = $derived(strokePx === undefined ? TOP_BAR.stroke : (strokePx * box) / size);
</script>

<svg viewBox={STROKE_VIEWBOX} width={size} height={size} fill="none" aria-hidden="true" data-contrast={contrast} style:stroke-width={stroke}>
  <path d={STROKE_ICONS[name]} />
</svg>

<style>
  svg {
    display: block;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
