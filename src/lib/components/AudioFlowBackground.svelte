<script lang="ts">
  import { mix, type Rgb, type Scene } from "../softLight";
  import { appState } from "../stores/app.svelte";
  import SoftLight from "./SoftLight.svelte";

  let { enabled = true }: { enabled?: boolean } = $props();

  const tint = $derived(enabled && !appState.ecoMode ? appState.coverTint : null);
  const scene = $derived.by<Scene | null>(() => {
    if (!tint) return null;
    const color: Rgb = [tint.r, tint.g, tint.b];
    // The darker the cover, the less of it, so a black cover does not make the page black.
    const strength = Math.min(1, Math.max(...color) / 110);
    return {
      base: mix(appState.themeColor(2), color, 0.11 * strength),
      lights: [{ x: 0.2, y: -0.15, reach: 1.45, color, strength: 0.42 * strength }],
    };
  });
</script>

<div class="pointer-events-none absolute inset-0 overflow-hidden" style="background-color: var(--theme-2);">
  {#if scene}<SoftLight {scene} class="absolute inset-0" />{/if}
</div>
