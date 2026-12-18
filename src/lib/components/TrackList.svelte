<script lang="ts">
  import { onMount } from "svelte";
  import { cachedCoverUrl, type TrackItem } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { appState } from "../stores/app.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    tracks: TrackItem[];
    contextUri?: string;
    emptyText?: string;
    compactMode?: boolean;
  }

  let {
    tracks,
    contextUri,
    emptyText = "Bu listede henüz parça yok.",
    compactMode = false,
  }: Props = $props();

  const OVERSCAN = 6;
  const rowHeight = $derived(compactMode || appState.layout === "compact" ? 44 : 52);

  let viewportEl = $state<HTMLDivElement | null>(null);
  let scrollTop = $state(0);
  let viewportHeight = $state(520);

  const totalHeight = $derived(tracks.length * rowHeight);
  const startIndex = $derived(Math.max(0, Math.floor(scrollTop / rowHeight) - OVERSCAN));
  const visibleCount = $derived(Math.ceil(viewportHeight / rowHeight) + OVERSCAN * 2);
  const endIndex = $derived(Math.min(tracks.length, startIndex + visibleCount));
  const visibleTracks = $derived(tracks.slice(startIndex, endIndex));
  const offsetY = $derived(startIndex * rowHeight);

  onMount(() => {
    if (!viewportEl) return;
    viewportHeight = viewportEl.clientHeight || 520;
    const ro = new ResizeObserver((entries) => {
      const h = entries[0]?.contentRect.height;
      if (h && h > 0) viewportHeight = h;
    });
    ro.observe(viewportEl);
    return () => ro.disconnect();
  });

  function handleScroll(e: Event) {
    scrollTop = (e.currentTarget as HTMLDivElement).scrollTop;
  }

  function formatDuration(ms: number): string {
    const totalSeconds = Math.floor(ms / 1000);
    const minutes = Math.floor(totalSeconds / 60);
    const seconds = totalSeconds % 60;
    return `${minutes}:${seconds.toString().padStart(2, "0")}`;
  }
</script>

{#if tracks.length === 0}
  <div class="rounded-xl bg-white/[0.02] px-6 py-10 text-center text-xs text-[#727783]">
    {emptyText}
  </div>
{:else}
  <div class="flex min-h-0 flex-1 flex-col">
    <div
      class="grid shrink-0 grid-cols-[2.25rem_1fr_1fr_3.5rem] gap-3 border-b border-white/[0.06] px-3 pb-2 text-[11px] text-[#6d727e]"
    >
      <span class="text-center">#</span>
      <span>Parça</span>
      <span class="hidden sm:block">Albüm</span>
      <span class="text-right">Süre</span>
    </div>

    <div
      bind:this={viewportEl}
      onscroll={handleScroll}
      class="min-h-0 flex-1 overflow-y-auto pt-1"
    >
      <div class="relative w-full" style="height: {totalHeight}px;">
        <div class="absolute inset-x-0 top-0" style="transform: translateY({offsetY}px);">
          {#each visibleTracks as track, idx (track.id + ":" + (startIndex + idx))}
            {@const absoluteIndex = startIndex + idx}
            {@const isCurrent = spotifyStore.playback?.track?.uri === track.uri}
            <button
              type="button"
              onclick={() => spotifyStore.playTrack(track, contextUri)}
              style="height: {rowHeight}px;"
              class="group grid w-full grid-cols-[2.25rem_1fr_1fr_3.5rem] items-center gap-3 rounded-xl px-3 text-left text-[13px] transition-colors hover:bg-white/[0.045] {isCurrent
                ? 'bg-white/[0.06]'
                : ''}"
            >
              <span class="flex items-center justify-center text-[11px] tabular-nums text-[#6d727e]">
                {#if isCurrent}
                  <Icon name="play" size={12} class="text-[#2ec26b]" />
                {:else}
                  <span class="group-hover:hidden">{absoluteIndex + 1}</span>
                  <span class="hidden text-[#d8dce3] group-hover:inline">
                    <Icon name="play" size={12} />
                  </span>
                {/if}
              </span>

              <div class="flex min-w-0 items-center gap-3">
                {#if track.albumImageUrl}
                  <img
                    src={cachedCoverUrl(track.albumImageUrl)}
                    alt={track.albumName}
                    loading="lazy"
                    decoding="async"
                    class="h-8 w-8 shrink-0 rounded-lg bg-white/[0.04] object-cover"
                  />
                {:else}
                  <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                    <Icon name="music" size={13} />
                  </div>
                {/if}

                <div class="min-w-0">
                  <div class="truncate font-normal {isCurrent ? 'text-[#2ec26b]' : 'text-[#eceef2]'}">
                    {track.name}
                  </div>
                  <div class="truncate text-[11.5px] text-[#878c98]">
                    {track.artists.join(", ")}
                  </div>
                </div>
              </div>

              <span class="hidden truncate text-[12px] text-[#7c818d] sm:block">
                {track.albumName}
              </span>

              <span class="text-right text-[11.5px] tabular-nums text-[#727783]">
                {formatDuration(track.durationMs)}
              </span>
            </button>
          {/each}
        </div>
      </div>
    </div>
  </div>
{/if}
