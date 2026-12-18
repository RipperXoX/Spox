<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { cachedCoverUrl, isTauriRuntime, openMainWindow } from "../ipc/commands";
  import Icon from "./Icon.svelte";

  const track = $derived(spotifyStore.playback?.track ?? null);
  const playing = $derived(Boolean(spotifyStore.playback?.isPlaying));
  const progressPct = $derived.by(() => {
    if (!track || track.durationMs <= 0) return 0;
    return Math.min(100, Math.max(0, ((spotifyStore.playback?.progressMs ?? 0) / track.durationMs) * 100));
  });

  onMount(() => {
    void spotifyStore.bootstrapMini();
    const pollId = setInterval(() => {
      if (!document.hidden && spotifyStore.isAuthenticated) {
        void spotifyStore.refreshPlayback();
      }
    }, 8000);
    return () => clearInterval(pollId);
  });

  // Smooth local progress bar ticker while playing in MiniPlayer window.
  $effect(() => {
    if (!playing) return;
    let lastTick = performance.now();
    const id = setInterval(() => {
      const now = performance.now();
      const delta = Math.max(0, Math.min(2000, Math.round(now - lastTick)));
      lastTick = now;
      if (document.hidden || !spotifyStore.playback?.track || !spotifyStore.playback.isPlaying) {
        return;
      }
      spotifyStore.playback.progressMs = Math.min(
        spotifyStore.playback.progressMs + delta,
        spotifyStore.playback.track.durationMs
      );
    }, 400);
    return () => clearInterval(id);
  });

  async function closeMini() {
    if (isTauriRuntime()) {
      await getCurrentWindow().close();
    }
  }

  async function expandMain() {
    await openMainWindow();
  }
</script>

<div class="relative flex h-screen w-screen flex-col overflow-hidden bg-[#151619] text-[#eceef2] ring-1 ring-white/[0.08]">
  <div
    data-tauri-drag-region
    class="flex flex-1 items-center gap-3 px-3"
  >
    {#if track?.albumImageUrl}
      <img
        src={cachedCoverUrl(track.albumImageUrl)}
        alt={track.albumName}
        class="pointer-events-none h-12 w-12 shrink-0 rounded-xl bg-white/[0.05] object-cover"
      />
    {:else}
      <div class="pointer-events-none flex h-12 w-12 shrink-0 items-center justify-center rounded-xl bg-[#202228] text-[#6d727e]">
        <Icon name="music" size={18} />
      </div>
    {/if}

    <div data-tauri-drag-region class="min-w-0 flex-1">
      <div data-tauri-drag-region class="truncate text-[13px] font-medium text-[#eceef2]">
        {track?.name ?? "Spox"}
      </div>
      <div data-tauri-drag-region class="truncate text-[11px] text-[#838894]">
        {track ? track.artists.join(", ") : "Çalan parça yok"}
      </div>
    </div>

    <div class="flex shrink-0 items-center gap-1">
      <button
        type="button"
        disabled={!spotifyStore.isAuthenticated}
        onclick={() => spotifyStore.previous()}
        class="flex h-7 w-7 items-center justify-center rounded-lg text-[#9a9fa8] hover:bg-white/[0.07] hover:text-white disabled:opacity-35"
        aria-label="Önceki"
      >
        <Icon name="prev" size={13} />
      </button>

      <button
        type="button"
        disabled={!spotifyStore.isAuthenticated}
        onclick={() => spotifyStore.togglePlayPause()}
        class="flex h-8 w-8 items-center justify-center rounded-full bg-[#eceef2] text-[#111214] hover:bg-white disabled:opacity-40"
        aria-label="Oynat / Duraklat"
      >
        <Icon name={playing ? "pause" : "play"} size={13} />
      </button>

      <button
        type="button"
        disabled={!spotifyStore.isAuthenticated}
        onclick={() => spotifyStore.next()}
        class="flex h-7 w-7 items-center justify-center rounded-lg text-[#9a9fa8] hover:bg-white/[0.07] hover:text-white disabled:opacity-35"
        aria-label="Sonraki"
      >
        <Icon name="next" size={13} />
      </button>
    </div>

    <div class="flex shrink-0 flex-col gap-0.5 pl-1">
      <button
        type="button"
        onclick={expandMain}
        class="flex h-5 w-5 items-center justify-center rounded text-[#6f7480] hover:bg-white/[0.07] hover:text-[#eceef2]"
        title="Ana pencereyi aç"
        aria-label="Ana pencereyi aç"
      >
        <Icon name="maximize" size={11} />
      </button>
      <button
        type="button"
        onclick={closeMini}
        class="flex h-5 w-5 items-center justify-center rounded text-[#6f7480] hover:bg-white/[0.07] hover:text-[#eceef2]"
        title="Mini oynatıcıyı kapat"
        aria-label="Mini oynatıcıyı kapat"
      >
        <Icon name="close" size={11} />
      </button>
    </div>
  </div>

  <div class="h-[3px] w-full bg-white/[0.08]">
    <div
      class="h-full bg-gradient-to-r from-[#38d9e8] to-[#5eead4] transition-[width] duration-300"
      style="width: {progressPct}%"
    ></div>
  </div>
</div>
