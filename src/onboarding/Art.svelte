<script lang="ts">
  /** Linea's own pictures: the cover of the demonstration's song, the video under the strip, and one more for the covers. */
  let { of }: { of: "houses" | "dusk" | "sea" } = $props();

  /** The houses: where each starts, how wide, how high its wall, its colour, and its roof's. */
  const HOUSES = [
    [0, 34, 62, "#b8552f", "#7c2f22"],
    [32, 30, 84, "#d99a4e", "#93402a"],
    [60, 38, 58, "#8f3a2c", "#5e241f"],
    [96, 30, 92, "#c8763c", "#85331f"],
    [124, 38, 66, "#e0ad62", "#a14a2b"],
  ] as const;
  const FRONT = [
    [-8, 44, 38, "#7a2d26", "#4c1a1c"],
    [36, 40, 48, "#c4643a", "#7b2c20"],
    [76, 44, 34, "#dd9f55", "#8f3e28"],
    [120, 48, 50, "#99402d", "#5a211e"],
  ] as const;
  const id = $props.id();
</script>

{#snippet row(houses: typeof HOUSES | typeof FRONT, ground: number)}
  {#each houses as [x, width, height, wall, roof], at (x)}
    <path fill={roof} d="M{x - 2} {ground - height}L{x + width / 2} {ground - height - 16}L{x + width + 2} {ground - height}Z" />
    <path fill={wall} d="M{x} {ground - height}h{width}v{height}h{-width}z" />
    {#each [0, 1, 2, 3] as window (window)}
      {@const [left, top] = [x + 7 + (window % 2) * (width - 21), ground - height + 9 + Math.floor(window / 2) * 18]}
      {#if top < ground - 8}<rect x={left} y={top} width="7" height="10" rx="1" fill={(at * 3 + window * 5) % 4 === 0 ? "#3b1b1e" : "#ffe2a0"} />{/if}
    {/each}
  {/each}
{/snippet}

{#if of === "houses"}
  <svg viewBox="0 0 160 160" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
    <defs>
      <linearGradient id="{id}-sky" x2="0" y2="1"><stop stop-color="#2b2036" /><stop offset=".6" stop-color="#7a4238" /><stop offset="1" stop-color="#c8743f" /></linearGradient>
    </defs>
    <path fill="url(#{id}-sky)" d="M0 0h160v160H0z" />
    <circle cx="122" cy="30" r="11" fill="#ffe9c2" />
    {#each [[20, 18], [44, 32], [70, 14], [96, 24], [146, 12], [12, 44]] as [x, y] (x)}<circle cx={x} cy={y} r="1" fill="#fff" opacity=".7" />{/each}
    {@render row(HOUSES, 142)}
    {@render row(FRONT, 160)}
  </svg>
{:else if of === "dusk"}
  <svg viewBox="0 0 460 259" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
    <defs>
      <linearGradient id="{id}-sky" x2="0" y2="1"><stop stop-color="#2b2f6b" /><stop offset=".55" stop-color="#8a5a9c" /><stop offset="1" stop-color="#f0a58a" /></linearGradient>
    </defs>
    <path fill="url(#{id}-sky)" d="M0 0h460v259H0z" />
    <circle cx="330" cy="118" r="36" fill="#ffe3c4" />
    <path fill="#6d4a8c" d="M0 170 74 122l64 36 72-56 78 62 62-32 110 48v109H0z" />
    <path fill="#46346f" d="M0 200q90-46 190-14t270-18v91H0z" />
    <path fill="#262350" d="M0 232q114-34 232-10t228-20v57H0z" />
  </svg>
{:else}
  <svg viewBox="0 0 160 160" aria-hidden="true">
    <defs>
      <linearGradient id="{id}-sky" x2="0" y2="1"><stop stop-color="#f7c98b" /><stop offset="1" stop-color="#ee7a5e" /></linearGradient>
    </defs>
    <path fill="url(#{id}-sky)" d="M0 0h160v160H0z" />
    <circle cx="80" cy="84" r="34" fill="#fff1d2" />
    <path fill="#1f7c86" d="M0 92q20-9 40 0t40 0 40 0 40 0v68H0z" />
    <path fill="#17616f" d="M0 114q20-9 40 0t40 0 40 0 40 0v46H0z" />
    <path fill="#0f4757" d="M0 137q20-9 40 0t40 0 40 0 40 0v23H0z" />
  </svg>
{/if}

<style>
  svg {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
