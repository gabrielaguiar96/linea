<script lang="ts">
  /** What the Home has to say at its bottom, and the button for it: the person's own music, or a new version. */
  let { bottom, name, text, button, action, onPress }: { bottom: number; name: string; text: string; button: string; action: string; onPress: () => void } = $props();
</script>

<div class="invite" style:bottom="{bottom}px" data-home-invite={name} data-home-said>
  <span data-contrast="meta">{text}</span>
  <button type="button" data-action={action} onclick={onPress}>{button}</button>
</div>

<style>
  .invite {
    position: absolute;
    left: 50%;
    display: flex;
    align-items: center;
    gap: 18px;
    box-sizing: border-box;
    max-width: calc(100% - 32px);
    height: 52px;
    padding: 0 9px 0 20px;
    border-radius: 26px;
    color: #fff;
    background: rgba(48, 42, 50, 0.74);
    /* In this order: the build drops the one without a prefix where it comes first. */
    -webkit-backdrop-filter: blur(26px) saturate(1.4);
    backdrop-filter: blur(26px) saturate(1.4);
    box-shadow:
      0 14px 40px rgba(0, 0, 0, 0.4),
      inset 0 0 0 0.5px rgba(255, 255, 255, 0.2);
    font-size: 13.5px;
    font-weight: 550;
    line-height: 17px;
    transform: translateX(-50%);
    animation: rise 500ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  span {
    width: max-content;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translate(-50%, 24px);
    }
  }
  button {
    flex: none;
    height: 34px;
    padding: 0 17px;
    border: 0;
    border-radius: 17px;
    color: #111;
    background: #fff;
    font: inherit;
    font-weight: 650;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .invite {
      animation: none;
    }
  }
</style>
