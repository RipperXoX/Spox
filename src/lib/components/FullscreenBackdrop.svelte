<script lang="ts">
  import { fade } from "svelte/transition";
  import { cachedCoverUrl } from "../ipc/commands";
  import { appState, type FullscreenBackground } from "../stores/app.svelte";
  import { mix, type Rgb, type Scene } from "../softLight";
  import AudioFlowBackground from "./AudioFlowBackground.svelte";
  import SoftLight from "./SoftLight.svelte";

  interface Props {
    kind: FullscreenBackground;
    coverUrl: string | null;
    /** The colours only drift while music plays. */
    moving: boolean;
  }

  let { kind, coverUrl, moving }: Props = $props();

  const tint = $derived(appState.coverTint ?? { r: 74, g: 127, b: 176 });
  const flow = $derived.by<Scene>(() => {
    const cover: Rgb = [tint.r, tint.g, tint.b];
    const accent = appState.accentRgb;
    const part = appState.isLight ? 0.7 : 1;
    return {
      base: mix(appState.themeColor(0), cover, 0.12),
      lights: [
        { x: 0.12, y: 0.05, reach: 1, color: cover, strength: 0.75 * part },
        { x: 0.95, y: 0.9, reach: 0.95, color: mix(cover, accent, 0.5), strength: 0.5 * part },
        { x: 0.55, y: 0.6, reach: 0.75, color: accent, strength: 0.2 * part },
      ],
    };
  });
  // How much of the theme lies over the picture: more when it would swallow the text.
  const veil = $derived.by(() => {
    const light = (tint.r * 0.299 + tint.g * 0.587 + tint.b * 0.114) / 255;
    return Math.round(appState.isLight ? 76 - light * 22 : 42 + light * 34);
  });
</script>

<div class="spox-f11-backdrop pointer-events-none absolute inset-0 overflow-hidden" aria-hidden="true">
  {#if appState.ecoMode || kind === "plain"}
    <!-- The colour of the theme shows through. -->
  {:else if kind === "tint"}
    <AudioFlowBackground />
  {:else}
    <div class="absolute inset-0" style="background-color: var(--theme-0);"></div>
    {#if kind === "cover" && coverUrl}
      {#key coverUrl}
        <img
          src={cachedCoverUrl(coverUrl, 128)}
          alt=""
          class="spox-f11-cover"
          in:fade={{ duration: 1100 }}
          out:fade={{ duration: 1100 }}
        />
      {/key}
      <div
        class="absolute inset-0 transition-[background-color] duration-1000"
        style:background-color={`color-mix(in srgb, var(--theme-0) ${veil}%, transparent)`}
      ></div>
      <div class="spox-grain absolute inset-0"></div>
    {:else}
      <SoftLight scene={flow} {moving} class="absolute inset-0" />
    {/if}
  {/if}
</div>
