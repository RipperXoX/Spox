<script lang="ts">
  import type { TrackItem } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";

  interface Props {
    tracks: TrackItem[];
    contextUri?: string;
    emptyText?: string;
  }

  let { tracks, contextUri, emptyText = "Bu listede henüz parça yok." }: Props = $props();

  function formatDuration(ms: number): string {
    const totalSeconds = Math.floor(ms / 1000);
    const minutes = Math.floor(totalSeconds / 60);
    const seconds = totalSeconds % 60;
    return `${minutes}:${seconds.toString().padStart(2, "0")}`;
  }
</script>

{#if tracks.length === 0}
  <div class="rounded-lg border border-dashed border-white/10 p-6 text-center text-xs text-zinc-500">
    {emptyText}
  </div>
{:else}
  <div class="overflow-hidden rounded-lg border border-white/8">
    <div
      class="grid grid-cols-[2.5rem_1fr_1fr_4rem] gap-3 border-b border-white/8 bg-white/[0.02] px-3 py-2 text-[11px] uppercase tracking-wider text-zinc-500"
    >
      <span>#</span>
      <span>Parça</span>
      <span class="hidden sm:block">Albüm</span>
      <span class="text-right">Süre</span>
    </div>

    <div class="divide-y divide-white/[0.04]">
      {#each tracks as track, i (track.id + i)}
        {@const isCurrent = spotifyStore.playback?.track?.uri === track.uri}
        <button
          type="button"
          onclick={() => spotifyStore.playTrack(track, contextUri)}
          class="grid w-full grid-cols-[2.5rem_1fr_1fr_4rem] items-center gap-3 px-3 py-2 text-left text-xs transition-colors hover:bg-white/[0.06] {isCurrent
            ? 'bg-emerald-500/10 text-emerald-300'
            : 'text-zinc-200'}"
        >
          <span class="text-[11px] tabular-nums text-zinc-500">
            {isCurrent ? "▶" : i + 1}
          </span>

          <div class="flex min-w-0 items-center gap-2.5">
            {#if track.albumImageUrl}
              <img
                src={track.albumImageUrl}
                alt={track.albumName}
                loading="lazy"
                decoding="async"
                class="h-8 w-8 shrink-0 rounded object-cover"
              />
            {:else}
              <div class="h-8 w-8 shrink-0 rounded bg-white/10"></div>
            {/if}

            <div class="min-w-0">
              <div class="truncate font-medium {isCurrent ? 'text-emerald-300' : 'text-white'}">
                {track.name}
              </div>
              <div class="truncate text-[11px] text-zinc-400">
                {track.artists.join(", ")}
              </div>
            </div>
          </div>

          <span class="hidden truncate text-[11px] text-zinc-400 sm:block">
            {track.albumName}
          </span>

          <span class="text-right text-[11px] tabular-nums text-zinc-500">
            {formatDuration(track.durationMs)}
          </span>
        </button>
      {/each}
    </div>
  </div>
{/if}
