<script lang="ts">
  import type { CoverTint } from "../ipc/commands";
  import type { Rgb, Scene } from "../softLight";
  import { appState } from "../stores/app.svelte";
  import DesktopLight from "./DesktopLight.svelte";
  import SoftLight from "./SoftLight.svelte";

  let { tint }: { tint: CoverTint | null } = $props();
  let noWallpaper = $state(false);

  const scene = $derived.by<Scene>(() => {
    const cover = appState.ambientTintEnabled ? tint : null;
    // A white cover would light the page up so much that the grey texts on it fade.
    const dim = cover ? Math.min(1, 150 / Math.max(cover.r, cover.g, cover.b, 1)) : 1;
    const color: Rgb = cover ? [cover.r * dim, cover.g * dim, cover.b * dim] : [74, 127, 176];
    return {
      base: appState.themeColor(0),
      lights: [
        { x: 0.08, y: -0.08, reach: 1.25, color, strength: 0.5 },
        { x: 1, y: 1.08, reach: 1.05, color: appState.accentRgb, strength: 0.16 },
      ],
    };
  });
</script>

{#if appState.isDesktop}<DesktopLight onMissing={(missing) => (noWallpaper = missing)} />{/if}
{#if appState.isGlass && (!appState.isDesktop || noWallpaper)}
  <SoftLight {scene} class="fixed inset-0 -z-10" />
{/if}
