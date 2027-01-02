/** Animations that go on for as long as music plays move in steps, and all on the same beat. One that
    steps on its own makes the browser draw the window once more, and a smooth one does so at the full
    rate of the screen. The steps in the styles fit this beat: a slow one is two quick ones. */
export const QUICK_MS = 1000 / 30;

const ENDLESS = /^spox-(live-bar|ring)$|-flow$/;
const WORD = /^spox-word-fill/;

/** Call it once for each window. */
export function keepTheBeat() {
  document.addEventListener("animationstart", ({ target, animationName }) => {
    const endless = ENDLESS.test(animationName);
    if (!endless && !WORD.test(animationName)) return;
    for (const animation of (target as Element).getAnimations()) {
      if (!(animation instanceof CSSAnimation) || animation.animationName !== animationName) continue;
      const from = animation.startTime;
      if (animation.playState !== "running" || typeof from !== "number") continue;
      if (endless) {
        // In Eco they run once, for no time at all.
        if (animation.effect?.getTiming().iterations === Infinity) animation.startTime = 0;
        continue;
      }
      const delay = animation.effect?.getTiming().delay ?? 0;
      animation.startTime = Math.round((from + delay) / QUICK_MS) * QUICK_MS - delay;
    }
  });
}
