<script lang="ts">
  import { cachedCoverUrl, type CoverTint } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";

  interface Props {
    enabled?: boolean;
  }

  let { enabled = true }: Props = $props();

  const coverUrl = $derived(spotifyStore.playback?.track?.albumImageUrl ?? null);
  const tint = $derived<CoverTint>(appState.coverTint ?? { r: 44, g: 82, b: 96 });
  const isLight = $derived(appState.theme === "light");
  const showTheme = $derived(enabled && !appState.ecoMode);

  const backdropStyle = $derived.by(() => {
    const { r, g, b } = tint;
    if (!showTheme) {
      return isLight ? "background: #f4f5f8;" : "background: #17191d;";
    }
    if (isLight) {
      return `background: linear-gradient(155deg, rgba(${r}, ${g}, ${b}, 0.28) 0%, rgba(${r}, ${g}, ${b}, 0.14) 55%, rgba(244, 245, 248, 0.96) 100%);`;
    }
    // Rich, cohesive Spotify/Apple Music-style album-color theme surface
    const rDark = Math.round(r * 0.42);
    const gDark = Math.round(g * 0.42);
    const bDark = Math.round(b * 0.42);
    const rDeep = Math.round(r * 0.18 + 14);
    const gDeep = Math.round(g * 0.18 + 16);
    const bDeep = Math.round(b * 0.18 + 20);
    return `background: linear-gradient(160deg, rgb(${rDark}, ${gDark}, ${bDark}) 0%, rgb(${rDeep}, ${gDeep}, ${bDeep}) 68%, #131519 100%);`;
  });
</script>

<div
  class="pointer-events-none absolute inset-0 overflow-hidden rounded-2xl transition-[background] duration-700"
  style={backdropStyle}
>
  {#if showTheme && coverUrl}
    <img
      src={cachedCoverUrl(coverUrl)}
      alt=""
      aria-hidden="true"
      class="absolute inset-0 h-full w-full scale-125 object-cover blur-[72px] saturate-125 transition-opacity duration-700"
      style="opacity: {isLight ? 0.14 : 0.24};"
    />
  {/if}

  <!-- Clean, soft vignette for effortless reading contrast -->
  <div
    class="absolute inset-0 {isLight
      ? 'bg-gradient-to-b from-white/35 via-transparent to-white/45'
      : 'bg-gradient-to-b from-black/25 via-transparent to-black/45'}"
  ></div>
</div>
