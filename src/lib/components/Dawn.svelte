<script lang="ts">
  import { mix, type Scene } from "../softLight";
  import { appState } from "../stores/app.svelte";
  import SoftLight from "./SoftLight.svelte";

  /** Soft light in the accent colour that comes up from below a full page. `rise` lifts it step by step. */
  let { rise = 0, still = false }: { rise?: number; still?: boolean } = $props();

  const scene = $derived.by<Scene>(() => {
    const base = appState.themeColor(0);
    const color = appState.accentRgb;
    const up = rise * 0.04;
    return {
      base,
      lights: [
        { x: 0.5, y: 1.32 - up, reach: 0.78, color, strength: 0.4 },
        { x: 0.12 + up, y: 1.12 - up, reach: 0.5, color: mix(color, base, 0.35), strength: 0.24 },
        { x: 0.92 - up, y: 1.08 - up, reach: 0.46, color: mix(color, [255, 255, 255], 0.2), strength: 0.15 },
      ],
    };
  });
</script>

<SoftLight {scene} moving={!still} class="absolute inset-0" />
