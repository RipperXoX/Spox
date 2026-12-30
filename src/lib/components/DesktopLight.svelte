<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import { currentMonitor, getCurrentWindow } from "@tauri-apps/api/window";
  import { getWallpaper, isTauriRuntime } from "../ipc/commands";
  import { look } from "../stores/look.svelte";

  /** The wallpaper of the desktop, exactly where it is behind the window, like through frosted glass.
      Windows could make the window itself see-through, but that stutters when it is moved. */
  let { onMissing }: { onMissing: (missing: boolean) => void } = $props();

  /** A wallpaper that moves is copied this often, and only while Spox is in front. */
  const MOVING_MS = 4000;
  const STILL_MS = 30_000;
  const FADE_MS = 2600;

  /// The newest one comes in over the one before.
  let pictures = $state<{ key: string; url: string }[]>([]);
  let box = $state({ x: 0, y: 0, width: window.screen.width, height: window.screen.height });
  /// In the pixels of the desktop.
  let screen: { x: number; y: number; width: number; height: number } | null = null;
  let same = 0;
  let busy = false;

  async function see() {
    if (busy) return;
    busy = true;
    try {
      const fresh = await getWallpaper(pictures.at(-1)?.key ?? null, screen);
      same = fresh ? 0 : same + 1;
      if (fresh) pictures = [...pictures.slice(-1), fresh];
    } catch {
      // For example a desktop of one colour.
      pictures = [];
      same += 1;
    } finally {
      busy = false;
    }
    onMissing(pictures.length === 0);
  }

  onMount(() => {
    if (!isTauriRuntime()) {
      void see();
      return;
    }
    const win = getCurrentWindow();
    let gone = false;
    let asked = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const place = async () => {
      if (asked) return;
      asked = true;
      try {
        const [at, now] = await Promise.all([win.innerPosition(), currentMonitor()]);
        if (gone || !now) return;
        // Counts the zoom of the page too.
        const px = window.devicePixelRatio;
        box = {
          x: (now.position.x - at.x) / px,
          y: (now.position.y - at.y) / px,
          width: now.size.width / px,
          height: now.size.height / px,
        };
        const other = !screen || screen.x !== now.position.x || screen.y !== now.position.y;
        screen = { ...now.position, ...now.size };
        // Each screen has its own.
        if (other) void see();
      } finally {
        asked = false;
      }
    };
    const next = () => {
      clearTimeout(timer);
      if (gone) return;
      timer = setTimeout(async () => {
        if (document.hasFocus() && !look.still) await see();
        next();
      }, same > 2 ? STILL_MS : MOVING_MS);
    };
    void place().then(next);
    const offs = [
      win.onMoved(() => void place()),
      win.onResized(() => void place()),
      win.onFocusChanged(({ payload }) => {
        void place();
        if (!payload) return;
        same = 0;
        void see().then(next);
      }),
    ];
    return () => {
      gone = true;
      clearTimeout(timer);
      for (const off of offs) void off.then((stop) => stop());
    };
  });
</script>

{#if pictures.length > 0}
  <div class="fixed inset-0 -z-10 overflow-hidden" aria-hidden="true">
    <div
      class="absolute top-0 left-0"
      style="width: {box.width}px; height: {box.height}px; transform: translate3d({box.x}px, {box.y}px, 0);"
    >
      {#each pictures as picture (picture.key)}
        <img
          src={picture.url}
          alt=""
          in:fade={{ duration: look.still || pictures.length < 2 ? 0 : FADE_MS }}
          class="absolute inset-0 h-full w-full max-w-none object-cover"
        />
      {/each}
    </div>
    <span class="absolute inset-0" style="background: rgba(12, 14, 19, 0.42);"></span>
  </div>
{/if}
