<script lang="ts">
  import { t } from "../i18n";
  import { itemMenu } from "../itemMenu.svelte";
  import { cachedCoverUrl } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";
</script>

<div class="flex min-h-0 flex-1 flex-col">
  <div class="mb-2 flex items-center justify-between">
    <span class="text-[11px] font-medium text-muted">
      {t("Son Çalınanlar ({0})", spotifyStore.recentTracks.length)}
    </span>
  </div>
  {#if spotifyStore.recentTracks.length === 0}
    <div class="flex flex-1 items-center justify-center text-center text-xs text-muted">
      {t("Henüz çalınan parça kaydı yok.")}
    </div>
  {:else}
    <div class="spox-page-scroll no-scrollbar min-h-0 flex-1 space-y-0.5 overflow-x-hidden overflow-y-auto">
      {#each spotifyStore.recentTracks as entry (entry.track.id + ":" + entry.playedAt)}
        {@const isCur = spotifyStore.playback?.track?.uri === entry.track.uri}
        <button
          type="button"
          onclick={() =>
            void spotifyStore.playTrack(entry.track, entry.contextUri ?? undefined)}
          oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: entry.track })}
          class="flex w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-start transition-colors hover:bg-white/[0.05]"
        >
          {#if !(appState.ecoMode && appState.ecoHideRowCovers)}
            {#if entry.track.albumImageUrl}
              <img
                src={cachedCoverUrl(entry.track.albumImageUrl, 32)}
                alt={entry.track.albumName}
                loading="lazy"
                decoding="async"
                class="h-8 w-8 shrink-0 rounded-lg object-cover"
              />
            {:else}
              <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-faint">
                <Icon name="music" size={12} />
              </div>
            {/if}
          {/if}
          <div class="min-w-0 flex-1">
            <div dir="auto" class="truncate text-xs {isCur ? 'font-medium text-ok' : 'text-ink'}">
              {entry.track.name}
            </div>
            <div dir="auto" class="truncate text-[11px] text-muted">
              {entry.track.artists.join(", ")}
            </div>
          </div>
        </button>
      {/each}
    </div>
  {/if}
</div>
