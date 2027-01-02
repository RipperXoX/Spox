<script lang="ts">
  import { untrack } from "svelte";
  import { sight } from "../sight.svelte";
  import { mixScenes, paint, type Scene } from "../softLight";

  interface Props {
    scene: Scene;
    /** Lets the lights wander slowly. */
    moving?: boolean;
    class?: string;
  }

  let { scene, moving = false, class: className = "" }: Props = $props();

  const CHANGE_MS = 1000;
  /// While something changes, fewer pixels are enough. The still picture is then painted sharp.
  const ROUGH = 7;
  /// The lights wander so slowly that more pictures would not be seen. Each one is painted by the CPU.
  const WANDER_MS = 125;
  const MOST_PIXELS = 2_600_000;

  let canvas = $state<HTMLCanvasElement>();
  let shown: Scene | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /// Goes on where it stopped when the music is paused.
  let wandered = 0;

  function draw(what: Scene, rough: boolean) {
    if (!canvas) return;
    const { clientWidth, clientHeight } = canvas;
    const full = clientWidth * clientHeight * devicePixelRatio ** 2;
    const scale = rough ? 1 / ROUGH : devicePixelRatio * Math.min(1, Math.sqrt(MOST_PIXELS / Math.max(1, full)));
    paint(canvas, Math.round(clientWidth * scale), Math.round(clientHeight * scale), what);
  }

  function wander(what: Scene): Scene {
    if (wandered === 0) return what;
    return {
      base: what.base,
      lights: what.lights.map((light, i) => ({
        ...light,
        x: light.x + 0.2 * Math.sin(wandered / (13 + i * 4)),
        y: light.y + 0.16 * Math.sin(wandered / (17 - i * 3)),
      })),
    };
  }

  $effect(() => {
    if (!canvas) return;
    const target = scene;
    const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const wanders = moving && !calm && !sight.hidden;
    const from = untrack(() => shown);
    const changes = from !== null && from.lights.length === target.lights.length && !calm;
    const start = performance.now();
    let last = start;

    const step = () => {
      const now = performance.now();
      const part = changes ? Math.min(1, (now - start) / CHANGE_MS) : 1;
      if (wanders) wandered += Math.min(0.5, (now - last) / 1000);
      last = now;
      shown = part < 1 ? mixScenes(from!, target, part * part * (3 - 2 * part)) : target;
      const goesOn = part < 1 || wanders;
      if (!document.hidden) draw(wander(shown), goesOn);
      if (goesOn) timer = setTimeout(step, part < 1 ? 33 : WANDER_MS);
    };
    step();

    // The old picture is stretched until the size stays the same for a moment.
    let known = `${canvas.clientWidth}x${canvas.clientHeight}`;
    let resizeTimer: ReturnType<typeof setTimeout> | undefined;
    const sizes = new ResizeObserver(() => {
      const size = `${canvas?.clientWidth}x${canvas?.clientHeight}`;
      if (size === known) return;
      known = size;
      clearTimeout(resizeTimer);
      resizeTimer = setTimeout(() => shown && draw(wander(shown), wanders), 120);
    });
    sizes.observe(canvas);
    return () => {
      clearTimeout(timer);
      clearTimeout(resizeTimer);
      sizes.disconnect();
    };
  });
</script>

<canvas bind:this={canvas} class="pointer-events-none h-full w-full {className}" aria-hidden="true"></canvas>
