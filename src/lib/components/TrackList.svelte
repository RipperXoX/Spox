<script lang="ts">
  import type { TrackItem } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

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
  <div class="rounded-xl bg-white/[0.02] px-6 py-10 text-center text-xs text-[#727783]">
    {emptyText}
  </div>
{:else}
  <div class="space-y-0.5">
    <div
      class="grid grid-cols-[2.25rem_1fr_1fr_3.5rem] gap-3 border-b border-white/[0.06] px-3 pb-2 text-[11px] text-[#6d727e]"
    >
      <span class="text-center">#</span>
      <span>Parça</span>
      <span class="hidden sm:block">Albüm</span>
      <span class="text-right">Süre</span>
    </div>

    {#each tracks as track, i (track.id + i)}
      {@const isCurrent = spotifyStore.playback?.track?.uri === track.uri}
      <button
        type="button"
        onclick={() => spotifyStore.playTrack(track, contextUri)}
        class="group grid w-full grid-cols-[2.25rem_1fr_1fr_3.5rem] items-center gap-3 rounded-xl px-3 py-2 text-left text-[13px] transition-colors hover:bg-white/[0.045] {isCurrent
          ? 'bg-white/[0.06]'
          : ''}"
      >
        <span class="flex items-center justify-center text-[11px] tabular-nums text-[#6d727e]">
          {#if isCurrent}
            <Icon name="play" size={12} class="text-[#2ec26b]" />
          {:else}
            <span class="group-hover:hidden">{i + 1}</span>
            <span class="hidden text-[#d8dce3] group-hover:inline">
              <Icon name="play" size={12} />
            </span>
          {/if}
        </span>

        <div class="flex min-w-0 items-center gap-3">
          {#if track.albumImageUrl}
            <img
              src={track.albumImageUrl}
              alt={track.albumName}
              loading="lazy"
              decoding="async"
              class="h-9 w-9 shrink-0 rounded-lg object-cover bg-white/[0.04]"
            />
          {:else}
            <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
              <Icon name="music" size={14} />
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
{/if}
