<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { cachedCoverUrl, getQueue, type TrackItem } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";

  let loading = $state(false);
  let remoteQueue = $state<TrackItem[]>([]);
  let queueReqSeq = 0;

  const fallbackContextUri = $derived.by(() => {
    if (spotifyStore.lastContextUri) return spotifyStore.lastContextUri;
    const activeTab = tabsStore.activeTab;
    if (activeTab?.kind === "playlist" && activeTab.playlistUri) {
      return activeTab.playlistUri;
    }
    if (activeTab?.kind === "liked" && spotifyStore.user?.id) {
      return `spotify:user:${spotifyStore.user.id}:collection`;
    }
    return undefined;
  });

  // If Spotify Web API queue is rate-limited or lags behind librespot, gracefully derive upcoming
  // tracks from the active playback context (playlist / liked songs) even when viewing Lyrics!
  const displayQueue = $derived.by(() => {
    if (remoteQueue.length > 0) return remoteQueue;
    const currentUri = spotifyStore.playback?.track?.uri;
    const ctx = spotifyStore.lastContextUri;
    let pool: TrackItem[] = [];

    if (ctx?.startsWith("spotify:playlist:")) {
      const pid = ctx.split(":").pop();
      if (pid) pool = spotifyStore.playlistTracks[pid] ?? [];
    } else if (ctx?.includes(":collection")) {
      pool = spotifyStore.likedTracks;
    }

    if (pool.length === 0) {
      const activeTab = tabsStore.activeTab;
      pool =
        activeTab?.kind === "playlist" && activeTab.playlistId
          ? (spotifyStore.playlistTracks[activeTab.playlistId] ?? [])
          : activeTab?.kind === "liked"
            ? spotifyStore.likedTracks
            : [];
    }

    if (!currentUri) return pool.slice(0, 20);
    const idx = pool.findIndex((t) => t.uri === currentUri);
    return idx >= 0 ? pool.slice(idx + 1, idx + 25) : pool.slice(0, 20);
  });

  async function refresh() {
    if (!spotifyStore.isAuthenticated) return;
    const seq = ++queueReqSeq;
    loading = true;
    try {
      const res = await getQueue();
      if (seq === queueReqSeq) {
        remoteQueue = res.queue;
      }
    } catch {
      if (seq === queueReqSeq) {
        remoteQueue = [];
      }
    } finally {
      if (seq === queueReqSeq) {
        loading = false;
      }
    }
  }

  onMount(() => {
    void refresh();
  });

  // Auto-refresh queue when active track changes or user enqueues a track.
  $effect(() => {
    const _trackUri = spotifyStore.playback?.track?.uri ?? null;
    const _ver = spotifyStore.queueVersion;
    void _trackUri;
    void _ver;
    untrack(() => {
      if (spotifyStore.isAuthenticated) {
        void refresh();
      }
    });
  });
</script>

<div class="flex min-h-0 flex-1 flex-col">
  {#if spotifyStore.playback?.track}
    {@const cur = spotifyStore.playback.track}
    <div class="mb-3">
      <div class="mb-1.5 text-[11px] font-medium text-[#727783]">Şimdi Çalıyor</div>
      <div class="flex items-center gap-2.5 rounded-xl bg-white/[0.05] p-2">
        {#if cur.albumImageUrl}
          <img src={cachedCoverUrl(cur.albumImageUrl)} alt={cur.albumName} class="h-9 w-9 rounded-lg object-cover" />
        {:else}
          <div class="flex h-9 w-9 items-center justify-center rounded-lg bg-white/[0.06] text-[#727783]">
            <Icon name="music" size={14} />
          </div>
        {/if}
        <div class="min-w-0">
          <div class="truncate text-xs font-medium text-[#2ec26b]">{cur.name}</div>
          <div class="truncate text-[11px] text-[#8b909c]">{cur.artists.join(", ")}</div>
        </div>
      </div>
    </div>
  {/if}

  <div class="mb-1.5 flex items-center justify-between">
    <span class="text-[11px] font-medium text-[#727783]">Sıradakiler</span>
    <button
      type="button"
      onclick={refresh}
      disabled={loading}
      class="text-[11px] text-[#7c818d] hover:text-[#eceef2] disabled:opacity-50"
    >
      {loading ? "..." : "Yenile"}
    </button>
  </div>

  {#if displayQueue.length === 0}
    <div class="flex flex-1 items-center justify-center text-center text-xs text-[#727783]">
      Sırada parça görünmüyor.
    </div>
  {:else}
    <div class="no-scrollbar min-h-0 flex-1 space-y-0.5 overflow-x-hidden overflow-y-auto pr-0.5">
      {#each displayQueue as track, idx (track.id + ":" + idx)}
        <button
          type="button"
          onclick={() =>
            spotifyStore.playTrack(track, remoteQueue.length === 0 ? fallbackContextUri : undefined)}
          class="flex w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors hover:bg-white/[0.05]"
        >
          {#if track.albumImageUrl}
            <img
              src={cachedCoverUrl(track.albumImageUrl)}
              alt={track.albumName}
              loading="lazy"
              decoding="async"
              class="h-8 w-8 shrink-0 rounded-lg object-cover"
            />
          {:else}
            <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
              <Icon name="music" size={12} />
            </div>
          {/if}
          <div class="min-w-0">
            <div class="truncate text-xs text-[#eceef2]">{track.name}</div>
            <div class="truncate text-[11px] text-[#7c818d]">{track.artists.join(", ")}</div>
          </div>
        </button>
      {/each}
    </div>
  {/if}
</div>
