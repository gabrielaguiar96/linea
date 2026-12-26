<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { cubicInOut } from "svelte/easing";
  import { fade } from "svelte/transition";
  import type { Account, SignIn } from "../home/home";
  import type { Form } from "../lib/forms";
  import { type StringKey, t } from "../lib/i18n";
  import { TOP_BAR } from "../lib/look";
  import StrokeIcon from "../lib/StrokeIcon.svelte";
  import { createTicker } from "../lib/ticker";
  import type { Size } from "../player/fit";
  import Art from "./Art.svelte";
  import Hero from "./Hero.svelte";
  import Places from "./Places.svelte";
  import { after, around, FORM_MS, LINE_MS, LYRICS_WITHIN_MS, type Offer, type Scene, sceneAfter, type Shown, shownForms, STAGE, stageIn, VIDEO, waveIn, wavePath } from "./onboarding";

  /**
   * The first opening, over the whole window with Home under it: the mark's line opens into a lyric, goes through the
   * window's forms, asks where the person listens and waits for a song. When one plays, the window under it is given to
   * that song (`onSong`, then `revealed`), and the line opens onto it. It asks for nothing twice: what is signed in or
   * installed says so by itself.
   */
  let {
    windowSize,
    active,
    covered,
    account,
    signIn,
    offer,
    covers,
    playing,
    lyricsKnown,
    revealed,
    given = null,
    onSignIn,
    onExtension,
    onHide,
    onMinimize,
    onScene,
    onHome,
    onSong,
    onGone,
  }: {
    windowSize: Size;
    /** The window is on the screen, and somebody may see it: nothing moves before. */
    active: boolean;
    /** Google's sheet is over it. */
    covered: boolean;
    account: Account | null;
    signIn: SignIn;
    offer: Offer;
    /** The Home's first covers. */
    covers: readonly string[];
    /** A song plays, in any player. */
    playing: boolean;
    /** Its lyrics are here, or there are none. */
    lyricsKnown: boolean;
    /** The song has the window, under this. */
    revealed: boolean;
    /** The gallery's: a scene, still. */
    given?: { scene: Scene; shown?: Shown; ms?: number } | null;
    onSignIn: () => void;
    onExtension: () => void;
    onHide: () => void;
    onMinimize: () => void;
    onScene?: (scene: Scene) => void;
    /** On to Home, or to the song, with the form the person picked, if any. */
    onHome: (form: Form | null) => void;
    onSong: (form: Form | null) => void;
    onGone: () => void;
  } = $props();

  const still = untrack(() => given !== null);
  const straight = still || matchMedia("(prefers-reduced-motion: reduce)").matches;
  const NAMES: Record<Shown, StringKey> = { one: "oneColumn", two: "twoColumns", bar: "onlyBar", strip: "overVideo" };
  const ICONS = { one: "oneColumn", two: "twoColumns", bar: "dock", strip: "clip" } as const;
  /** How long the last scene is there before a song that already plays takes it. */
  const SAID_MS = 1_400;
  const OPENS_MS = 1_150;
  /** The line that waited lies flat first. */
  const FLAT_MS = 200;

  let scene = $state<Scene>(untrack(() => given?.scene ?? "mark"));
  let shown = $state<Shown>(untrack(() => given?.shown ?? "one"));
  let picked = $state<Shown | null>(null);
  const forms = $derived(shownForms(offer));
  const stage = $derived(stageIn(windowSize));

  /** The clock of what moves by itself: the demonstration's song, and the line that waits. */
  let now = $state(0);
  let from = 0;
  /** With reduced motion, a line at a time. */
  const ms = $derived(given?.ms ?? (straight ? (Math.floor(now / LINE_MS) + 0.9) * LINE_MS : now));
  const ticker = createTicker({
    request: (frame) => requestAnimationFrame(frame),
    cancel: (handle) => cancelAnimationFrame(handle as number),
    onFrame: () => (now = performance.now() - from),
  });
  $effect(() => ticker.setActive(!still && active && !covered && (scene === "lyric" || scene === "forms" || (scene === "play" && !straight))));

  onDestroy(() => ticker.setActive(false));

  function go(to: Scene) {
    // The song starts once the line has opened, and goes on from there through the forms.
    if (to === "lyric" || to === "play") [from, now] = [performance.now() + (to === "lyric" ? 900 : 0), to === "lyric" ? -900 : 0];
    scene = to;
    onScene?.(to);
  }
  const next = () => (scene === "play" ? undefined : go(sceneAfter(scene)));
  const skip = () => (scene === "play" ? undefined : go("play"));

  // One form after another, until the person picks one.
  $effect(() => {
    if (still || straight || !active || scene !== "forms" || picked !== null) return;
    const timer = setInterval(() => (shown = after(forms, shown)), FORM_MS);
    return () => clearInterval(timer);
  });
  const pick = (form: Shown) => ([picked, shown] = [form, form]);
  /** The strip is the extension's, and no form to leave the window in. */
  const form = $derived(picked === "strip" ? null : picked);

  // --- The song ---
  let going = $state(false);
  /** On to a song: this one's, or one asked for elsewhere (the tray). */
  const leaves = $derived(going || revealed);
  let heard = $state(false);
  /** The line, higher as the song comes, and flat again to open. */
  let lift = $state(1);
  $effect(() => {
    if (still || !active || covered || scene !== "play" || going || !playing) return;
    const wait = setTimeout(() => (heard = true), straight ? 0 : SAID_MS);
    return () => clearTimeout(wait);
  });
  $effect(() => {
    if (!heard || leaves || !active || covered) return;
    if (!playing) return void ([heard, lift] = [false, 1]); // stopped meanwhile: it waits again
    const wait = setTimeout(
      () => {
        going = true;
        onSong(form);
      },
      lyricsKnown ? 0 : LYRICS_WITHIN_MS,
    );
    return () => clearTimeout(wait);
  });
  $effect(() => {
    if (!heard || straight) return;
    const step = setInterval(() => (lift = going ? lift * 0.6 : Math.min(5, lift + 0.35)), 40);
    return () => clearInterval(step);
  });

  let dialog: HTMLElement;
  let root: HTMLElement;
  /** The line in two, on the edges of what opens. */
  let above = $state<HTMLElement | null>(null);
  let below = $state<HTMLElement | null>(null);
  let opening = $state(false);
  $effect(() => {
    if (!leaves) return;
    if (!revealed) {
      // The song was gone before the window was its own.
      const late = setTimeout(onGone, 3_000);
      return () => clearTimeout(late);
    }
    return untrack(() => {
      if (straight || !active) return onGone();
      opening = true;
      const line = waveIn(windowSize);
      const across = { ...line, x: 0, width: windowSize.width };
      const whole = { x: 0, y: 0, ...windowSize };
      const timing = { duration: OPENS_MS, delay: FLAT_MS, fill: "both" } as const;
      const stretches = "cubic-bezier(.65,0,.35,1)";
      const opens = "cubic-bezier(.65,0,.15,1)";
      const edge = (of: HTMLElement | null, y: number, to: number) =>
        of?.animate(
          [
            { transform: `translate(${line.x}px, ${y}px) scaleX(${line.width / windowSize.width})`, opacity: 1, easing: stretches },
            { transform: `translate(0, ${y}px)`, opacity: 1, offset: 0.38, easing: opens },
            { transform: `translate(0, ${to}px)`, opacity: 0 },
          ],
          timing,
        );
      const edges = [edge(above, line.y - 1, -2), edge(below, line.y + line.height - 1, windowSize.height)];
      const way = root.animate(
        [
          { clipPath: around(line, windowSize), easing: stretches },
          { clipPath: around(across, windowSize), offset: 0.38, easing: opens },
          { clipPath: around(whole, windowSize) },
        ],
        timing,
      );
      way.onfinish = onGone;
      return () => [way, ...edges].forEach((one) => one?.cancel());
    });
  });

  onMount(() => onScene?.(scene));
  // The keyboard is here, and is back once Google's sheet closes.
  $effect(() => {
    if (!covered && !still) dialog.focus({ preventScroll: true });
  });
</script>

<svelte:window
  onkeydown={(event) => {
    if (covered || event.defaultPrevented) return;
    if (event.key === "Escape") skip();
    else if (event.key === "Enter" && !(event.target instanceof Element && event.target.closest("button"))) next();
  }}
/>

<div class="onboarding window-shape" class:straight role="dialog" aria-modal="true" tabindex="-1" bind:this={dialog} aria-label={t("onboarding")} inert={covered || leaves} data-onboarding={scene} out:fade={{ duration: straight || opening ? 0 : 350, easing: cubicInOut }}>
  <div class="all" bind:this={root} data-tauri-drag-region>
    <div class="light light--one" class:on={scene === "mark" || scene === "places" || scene === "play"} style:--light={scene === "places" ? "143, 43, 85" : "61, 87, 216"}></div>
    <div class="light light--two" class:on={scene === "mark" || scene === "places" || scene === "play"} style:--light={scene === "mark" ? "122, 63, 192" : scene === "places" ? "47, 85, 208" : "42, 143, 138"}></div>
    <div class="desk" class:on={scene === "forms"}></div>

    <div class="stage" style:width="{STAGE.width}px" style:height="{STAGE.height}px" style:transform="translate({stage.x}px, {stage.y}px) scale({stage.scale})" data-tauri-drag-region>
      <div class="work" class:on={scene === "forms"} class:back={shown === "strip"} aria-hidden="true"><i></i><i></i></div>
      <div class="video" class:on={scene === "forms" && shown === "strip"} style:left="{VIDEO.x}px" style:top="{VIDEO.y}px" style:width="{VIDEO.width}px" style:height="{VIDEO.height}px" aria-hidden="true"><Art of="dusk" /></div>

      <Hero shown={scene === "lyric" ? "full" : scene === "forms" ? shown : "line"} seen={scene === "mark" || scene === "lyric" || scene === "forms"} {ms} {windowSize} {straight} />

      {#if scene === "play"}
        <svg class="wave" viewBox="0 0 {STAGE.width} {STAGE.height}" aria-hidden="true" class:gone={opening}><path d={wavePath(ms, straight ? 0 : lift)} /></svg>
      {/if}

      <div class="words mark" class:on={scene === "mark"} aria-hidden={scene !== "mark"}>
        <h1 aria-label="Linea" data-contrast="current">{#each "Linea" as letter, at (at)}<span style:--nth={at}>{letter}</span>{/each}</h1>
        <p data-contrast="meta">{t("onboardingMark")}</p>
      </div>
      <div class="words forms" class:on={scene === "forms"} aria-hidden={scene !== "forms"}>
        {#key shown}<h1 class="caption" data-contrast="current">{t(NAMES[shown])}.</h1>{/key}
      </div>
      <div class="words where" class:on={scene === "places"} aria-hidden={scene !== "places"}><h1 data-contrast="current">{t("places")}</h1></div>
      <div class="words play" class:on={scene === "play" && !leaves} aria-hidden={scene !== "play"}><h1 data-contrast="current">{t("onboardingPlay")}</h1></div>

      <Places seen={scene === "places"} {account} {signIn} {offer} {covers} {straight} {onSignIn} {onExtension} />

      {#if scene === "forms"}
        <div class="picker" role="group" aria-label={t("onboarding")}>
          {#each forms as one (one)}
            <button type="button" class:lit={shown === one} aria-pressed={picked === one} aria-label={t(NAMES[one])} title={t(NAMES[one])} data-onboarding-form={one} onclick={() => pick(one)}><StrokeIcon name={ICONS[one]} contrast="control" /></button>
          {/each}
        </div>
      {/if}
      <div class="foot" class:aside={scene === "lyric"} class:gone={leaves}>
        {#if scene === "play"}
          <button class="quiet" type="button" data-action="onboardingHome" data-contrast="meta" onclick={() => onHome(form)}>{t("onboardingHome")}</button>
        {:else}
          <button class="next" class:first={scene === "mark"} type="button" data-action="onboardingNext" onclick={next}>{t(scene === "mark" ? "onboardingStart" : "onboardingNext")}</button>
        {/if}
      </div>
    </div>

    <div class="bar" class:gone={opening} style:height="{TOP_BAR.height}px" style:padding="0 {TOP_BAR.padX}px" style:color={TOP_BAR.color} data-tauri-drag-region>
      <div class="bar__inner" data-optic="top-bar" data-tauri-drag-region>
        <button type="button" aria-label={t("hideWindow")} title={t("hideWindow")} data-action="hideWindow" onclick={onHide}><StrokeIcon name="close" contrast="control" /></button>
        <button type="button" aria-label={t("minimize")} title={t("minimize")} data-action="minimize" onclick={onMinimize}><StrokeIcon name="minimize" contrast="control" /></button>
        <span data-tauri-drag-region></span>
        {#if scene !== "play"}<button class="skip" type="button" data-action="onboardingSkip" data-contrast="control" onclick={skip}>{t("onboardingSkip")}</button>{/if}
      </div>
    </div>
  </div>
  <i class="edge" class:opening bind:this={above}></i>
  <i class="edge" class:opening bind:this={below}></i>
</div>

<style>
  .onboarding,
  .all {
    position: absolute;
    inset: 0;
    color: #fff;
  }
  /* Over the screens' own layers, and under Google's sheet (`App.svelte`). */
  .onboarding {
    z-index: 30;
    outline: none;
  }
  .all {
    overflow: hidden;
    background: #0a0b12;
  }
  .light {
    position: absolute;
    width: 125%;
    height: 150%;
    opacity: 0;
    background: radial-gradient(closest-side, rgba(var(--light), 0.62), rgba(var(--light), 0.2) 52%, transparent);
    transition: opacity 1600ms;
  }
  .light.on {
    opacity: 1;
  }
  .light--one {
    top: -80%;
    left: -48%;
    animation: one 13s ease-in-out infinite alternate;
  }
  .light--two {
    top: 6%;
    right: -56%;
    opacity: 0;
    animation: two 16s ease-in-out infinite alternate;
  }
  .light--two.on {
    opacity: 0.7;
  }
  @keyframes one {
    to {
      transform: translate(17%, 12%) scale(1.12);
    }
  }
  @keyframes two {
    to {
      transform: translate(-14%, -13%) scale(1.15);
    }
  }
  .desk {
    position: absolute;
    inset: 0;
    background: linear-gradient(160deg, #20304f, #3c2b58 52%, #8a4a5c);
    opacity: 0;
    transition: opacity 900ms;
  }
  .desk.on {
    opacity: 1;
  }
  .stage {
    position: absolute;
    top: 0;
    left: 0;
    transform-origin: 0 0;
  }
  .work {
    position: absolute;
    inset: 0;
    opacity: 0;
    transform: scale(1.12);
    transition:
      opacity 900ms,
      transform 1500ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .work.on {
    opacity: 1;
    transform: none;
  }
  .work.back {
    opacity: 0.25;
    transform: scale(0.96);
  }
  .work i {
    position: absolute;
    top: 78px;
    left: 64px;
    width: 372px;
    height: 248px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.06);
    box-shadow:
      0 20px 50px rgba(0, 0, 0, 0.25),
      inset 0 0 0 0.5px rgba(255, 255, 255, 0.16);
  }
  .work i + i {
    top: 48px;
    left: 392px;
    width: 260px;
    height: 200px;
  }
  .work i::before {
    content: "";
    position: absolute;
    top: 12px;
    left: 14px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.4);
    box-shadow:
      14px 0 rgba(255, 255, 255, 0.27),
      28px 0 rgba(255, 255, 255, 0.27);
  }
  .work i::after {
    content: "";
    position: absolute;
    inset: 42px 26px 24px;
    background: repeating-linear-gradient(rgba(255, 255, 255, 0.12) 0 7px, transparent 7px 21px);
  }
  .video {
    position: absolute;
    overflow: hidden;
    border-radius: 14px;
    box-shadow: 0 26px 70px rgba(0, 0, 0, 0.5);
    opacity: 0;
    transform: scale(0.9) translateY(24px);
    transition:
      opacity 500ms,
      transform 900ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .video.on {
    opacity: 1;
    transform: none;
  }
  .wave {
    position: absolute;
    inset: 0;
    overflow: visible;
    fill: none;
    stroke: #fff;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: opacity 80ms 180ms;
    animation: comes 1000ms 400ms backwards;
  }
  .edge {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 2px;
    background: #fff;
    box-shadow:
      0 0 18px rgba(127, 155, 255, 0.9),
      0 0 46px rgba(91, 124, 250, 0.6);
    transform-origin: 0 0;
    visibility: hidden;
  }
  .edge.opening {
    visibility: visible;
  }
  @keyframes comes {
    from {
      opacity: 0;
    }
  }
  .words {
    position: absolute;
    right: 0;
    left: 0;
    text-align: center;
    opacity: 0;
    visibility: hidden;
    transform: translateY(16px);
    pointer-events: none;
    transition:
      opacity 350ms,
      transform 350ms,
      visibility 0s 350ms;
  }
  .words.on {
    opacity: 1;
    visibility: visible;
    transform: none;
    transition:
      opacity 900ms 350ms,
      transform 1100ms 350ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  h1 {
    margin: 0;
    font-size: 34px;
    font-weight: 760;
    letter-spacing: -0.026em;
    line-height: 42px;
  }
  .mark {
    top: 152px;
  }
  .mark h1 {
    font-size: 84px;
    font-weight: 800;
    letter-spacing: -0.05em;
    line-height: 92px;
  }
  .mark h1 span {
    display: inline-block;
    animation: rise 1000ms calc(500ms + var(--nth) * 70ms) cubic-bezier(0.22, 1, 0.36, 1) backwards;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(44px) scale(0.9);
    }
  }
  .mark p {
    margin: 36px 0 0;
    color: rgba(255, 255, 255, 0.77);
    font-size: 18px;
    line-height: 26px;
  }
  .forms {
    top: 352px;
  }
  .caption {
    font-size: 26px;
    line-height: 32px;
    animation: said 600ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  @keyframes said {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  .where {
    top: 60px;
  }
  .play {
    top: 164px;
  }
  .foot {
    position: absolute;
    right: 0;
    bottom: 22px;
    left: 0;
    display: flex;
    justify-content: center;
    pointer-events: none;
    transition: opacity 300ms;
  }
  .foot.aside {
    justify-content: flex-end;
    padding-right: 34px;
  }
  .gone {
    opacity: 0;
  }
  .foot button {
    height: 42px;
    border: 0;
    border-radius: 21px;
    font: inherit;
    font-size: 14.5px;
    font-weight: 650;
    cursor: pointer;
    pointer-events: auto;
    transition: transform 250ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .next {
    padding: 0 28px;
    color: #111;
    background: #fff;
    box-shadow: 0 8px 30px rgba(0, 0, 0, 0.33);
  }
  .next:hover {
    transform: scale(1.05);
  }
  .next:active {
    transform: scale(0.96);
  }
  .next.first {
    animation: up 900ms 1700ms cubic-bezier(0.22, 1, 0.36, 1) backwards;
  }
  @keyframes up {
    from {
      opacity: 0;
      transform: translateY(20px);
    }
  }
  .quiet {
    padding: 0 20px;
    color: rgba(255, 255, 255, 0.75);
    background: none;
    animation: comes 900ms 1200ms backwards;
  }
  .quiet:hover {
    color: #fff;
  }
  .picker {
    position: absolute;
    bottom: 26px;
    left: 28px;
    display: flex;
    gap: 2px;
    animation: comes 500ms;
  }
  .picker button,
  .bar button {
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    color: inherit;
    background: none;
    cursor: pointer;
  }
  .picker button {
    width: 34px;
    height: 34px;
    border-radius: 9px;
    color: rgba(255, 255, 255, 0.75);
    transition: background-color 300ms;
  }
  .picker .lit {
    color: #fff;
    background: rgba(255, 255, 255, 0.17);
  }
  .bar {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
    box-sizing: border-box;
    transition: opacity 200ms;
  }
  .bar__inner {
    display: flex;
    align-items: center;
    height: 100%;
  }
  .bar span {
    flex: 1;
    align-self: stretch;
  }
  .bar .skip {
    width: auto;
    padding: 0 10px;
    font: inherit;
    font-size: 13px;
    font-weight: 550;
  }
  .bar button:hover {
    color: #fff;
  }
  button:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 2px;
  }
  .straight,
  .straight :global(*) {
    animation: none !important;
    transition: none !important;
  }
</style>
