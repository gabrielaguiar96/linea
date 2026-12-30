// An animation that script made is let go by hand. WebKit keeps each one for as long as the
// page is there, cancelled or ended, and with it its element and whatever its `onfinish` reaches: a list of lyrics for every
// song, and for every way to the bar (measured; in WebKit's source, `WebAnimation::virtualHasPendingActivity` and
// `KeyframeEffect::m_target`). With no effect and nobody to tell, it holds nothing.
// Never for a transition of the CSS's (`getAnimations`): the element still counts it as its own, and the next change of its style
// reads the effect that is no more, which ends the page (`updateCSSTransitionsForStyleableAndProperty`). CSS ends those.

/** Ends an animation made by `animate`, and it keeps neither an element nor who waited for its end. */
export function letGo(animation: Animation): void {
  animation.cancel();
  animation.effect = null;
  animation.onfinish = null;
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
