// The playhead's frame loop: it runs only while it has something to animate (visible and playing),
// and when it starts again it paints one frame at once, so the position lands where it belongs
// instead of animating the gap.

export interface TickerHost {
  request: (frame: () => void) => unknown;
  cancel: (handle: unknown) => void;
  onFrame: () => void;
}

export function createTicker(host: TickerHost): { setActive: (active: boolean) => void } {
  let handle: unknown = null;
  const loop = () => {
    host.onFrame();
    handle = host.request(loop);
  };
  return {
    setActive(active: boolean) {
      if (active && handle === null) {
        loop();
      } else if (!active && handle !== null) {
        host.cancel(handle);
        handle = null;
      }
    },
  };
}
