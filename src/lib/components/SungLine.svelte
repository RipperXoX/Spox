<script lang="ts">
  import { untrack } from "svelte";
  import type { LyricLine } from "../ipc/commands";
  import { QUICK_MS } from "../beat";
  import { sight } from "../sight.svelte";
  import { EARLY_MS } from "../sungLine.svelte";
  import { appState } from "../stores/app.svelte";

  interface Props {
    line: LyricLine;
    /** This is the line being sung. */
    active: boolean;
    progressMs: number;
    playing: boolean;
    /** When the next line begins, which ends the last word. */
    nextMs?: number;
    /** Shown for a line without words, which is a pause in the singing. */
    pause?: string;
  }

  let { line, active, progressMs, playing, nextMs, pause = "···" }: Props = $props();

  /** A word held for longer than this is done filling anyway. */
  const LONGEST_WORD_MS = 1600;
  /** The position only comes every now and then. Up to this it is just late. */
  const DRIFT_MS = 120;

  const words = $derived(active && !appState.calm && !sight.hidden && line.words?.length ? line.words : null);

  // The browser fills the words by itself from this moment on, so nothing has to run for each frame.
  let start = $state.raw({ at: 0, now: 0, turn: 0 });

  $effect(() => {
    if (!words) return;
    const at = progressMs;
    const runs = playing;
    untrack(() => {
      const expected = start.at + (runs ? performance.now() - start.now : 0);
      if (start.turn > 0 && Math.abs(at - expected) < DRIFT_MS) return;
      start = { at, now: performance.now(), turn: start.turn + 1 };
    });
  });

  // A pause stops the filling where it is. The clock has to stand still as well. Out of sight nothing
  // fills, and it begins anew after that.
  $effect(() => {
    void [playing, sight.hidden];
    untrack(() => {
      if (start.turn > 0) start = { at: progressMs, now: performance.now(), turn: start.turn + 1 };
    });
  });

  /** In steps of the beat. */
  function stepsOf(index: number): number {
    const from = line.words![index].timeMs;
    // The next line comes a little early, and the last word has to be full by then.
    const to = line.words![index + 1]?.timeMs ?? (nextMs ? nextMs - EARLY_MS - 60 : from + LONGEST_WORD_MS);
    return Math.round(Math.max(80, Math.min(LONGEST_WORD_MS, to - from)) / QUICK_MS);
  }
</script>

{#if line.words?.length && !appState.calm}<span class={words && start.turn > 0 ? "spox-sung-line" : ""}
    >{#key start.turn}{#each line.words as word, i (i)}<span
          class="spox-word"
          style={words && start.turn > 0
            ? `animation-duration: ${stepsOf(i) * QUICK_MS}ms; animation-timing-function: steps(${stepsOf(i)}); animation-delay: ${word.timeMs - start.at}ms; animation-play-state: ${playing ? "running" : "paused"};`
            : undefined}>{word.text}</span>{/each}{/key}</span>{:else}{line.text || pause}{/if}
