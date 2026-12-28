import type { LyricLine } from "./ipc/commands";

/** A line lights up a little early, so it can be read when it is sung. */
export const EARLY_MS = 150;

interface Now {
  lines: LyricLine[] | undefined;
  progressMs: number;
  playing: boolean;
}

function lineAt(lines: LyricLine[], ms: number): number {
  let low = 0;
  let high = lines.length;
  while (low < high) {
    const middle = (low + high) >>> 1;
    if (lines[middle].timeMs <= ms) low = middle + 1;
    else high = middle;
  }
  return low - 1;
}

/** Which line is sung. The position only moves on every now and then, so the next line has a timer of its own. */
export function followLines(now: () => Now): { readonly index: number } {
  let index = $state(-1);

  $effect(() => {
    const { lines, progressMs, playing } = now();
    if (!lines?.length) {
      index = -1;
      return;
    }
    const since = performance.now();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = () => {
      const at = progressMs + EARLY_MS + (playing ? performance.now() - since : 0);
      const current = lineAt(lines, at);
      index = current;
      const next = lines[current + 1];
      if (playing && next && !document.hidden) timer = setTimeout(look, Math.max(4, next.timeMs - at));
    };
    look();
    return () => clearTimeout(timer);
  });

  return {
    get index() {
      return index;
    },
  };
}
