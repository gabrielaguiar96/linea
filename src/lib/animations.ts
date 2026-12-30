// An animation that script made, or was given by `getAnimations`, is let go by hand. WebKit keeps each one for as long as the
// page is there, cancelled or ended, and its element with it: a list of lyrics for every song (measured; and `KeyframeEffect`
// holds its target, `WebAnimation` its timeline, in WebKit's source). With no effect it holds nothing.

/** Ends the animation, and it keeps no element. */
export function letGo(animation: Animation): void {
  animation.cancel();
  animation.effect = null;
}

/** For the element of an `out:` transition (`{@attach letGoOnLeaving}`): as it goes, so do the animations made on it. Svelte makes
 *  one even for a transition that takes no time, and leaves it there. */
export function letGoOnLeaving(element: Element): () => void {
  const made: Animation[] = [];
  element.animate = (...asked) => {
    const animation = Element.prototype.animate.apply(element, asked);
    made.push(animation);
    return animation;
  };
  return () => made.splice(0).forEach(letGo);
}
