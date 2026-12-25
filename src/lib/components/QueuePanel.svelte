<script lang="ts">
  import { untrack } from "svelte";
  import {
    cachedCoverUrl,
    clearQueue,
    getQueue,
    moveQueueTrack,
    removeQueueTrack,
    type TrackItem,
  } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { appState } from "../stores/app.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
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

  const ecoQueueLimited = $derived(appState.ecoMode && appState.ecoLimitQueue5);
  const ecoHideCovers = $derived(appState.ecoMode && appState.ecoHideRowCovers);

  // If Spotify Web API queue is rate-limited or lags behind librespot, gracefully derive upcoming
  // tracks from the active playback context (playlist / liked songs) even when viewing Lyrics!
  const fullQueue = $derived.by(() => {
    if (spotifyStore.audioEngineMode !== "native" && spotifyStore.officialQueue.length > 0) {
      return spotifyStore.officialQueue;
    }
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

    if (!currentUri) return [];
    const idx = pool.findIndex((t) => t.uri === currentUri);
    return idx >= 0 ? pool.slice(idx + 1, idx + 25) : [];
  });

  const displayQueue = $derived(ecoQueueLimited ? fullQueue.slice(0, 5) : fullQueue);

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

  async function handleMove(fromIdx: number, toIdx: number) {
    if (toIdx < 0 || toIdx >= remoteQueue.length || fromIdx === toIdx) return;
    const next = [...remoteQueue];
    const [moved] = next.splice(fromIdx, 1);
    next.splice(toIdx, 0, moved);
    remoteQueue = next;
    await moveQueueTrack(fromIdx, toIdx);
  }

  async function handleRemove(idx: number) {
    const prev = remoteQueue;
    remoteQueue = remoteQueue.filter((_, i) => i !== idx);
    try {
      await removeQueueTrack(idx);
    } catch {
      remoteQueue = prev;
    }
  }

  async function handleClear() {
    const prev = remoteQueue;
    remoteQueue = [];
    try {
      await clearQueue();
      spotifyStore.showToast("Sıra temizlendi");
    } catch {
      remoteQueue = prev;
    }
  }

  // Runs on mount and auto-refreshes when active track changes or user enqueues a track.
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
          <img src={cachedCoverUrl(cur.albumImageUrl, 36)} alt={cur.albumName} class="h-9 w-9 rounded-lg object-cover" />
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
    <div class="flex items-center gap-1.5">
      <span class="text-[11px] font-medium text-[#727783]">
        Sıradakiler ({displayQueue.length})
      </span>
      {#if ecoQueueLimited}
        <span class="rounded bg-[#38d9e8]/12 px-1.5 py-0.5 text-[9.5px] font-medium text-[#38d9e8]">
          Eco • 5
        </span>
      {/if}
    </div>
    <div class="flex items-center gap-2">
      {#if remoteQueue.length > 0}
        <button
          type="button"
          onclick={() => void handleClear()}
          class="text-[11px] text-[#7c818d] hover:text-red-300"
        >
          Temizle
        </button>
      {/if}
      <button
        type="button"
        onclick={refresh}
        disabled={loading}
        class="text-[11px] text-[#7c818d] hover:text-[#eceef2] disabled:opacity-50"
      >
        {loading ? "..." : "Yenile"}
      </button>
    </div>
  </div>

  {#if displayQueue.length === 0}
    <div class="flex flex-1 items-center justify-center text-center text-xs text-[#727783]">
      Sırada parça görünmüyor.
    </div>
  {:else}
    <div class="spox-page-scroll no-scrollbar min-h-0 flex-1 space-y-0.5 overflow-x-hidden overflow-y-auto">
      {#each displayQueue as track, idx (track.id + ":" + idx)}
        <div
          class="group flex w-full items-center gap-2 rounded-xl px-2 py-1.5 transition-colors hover:bg-white/[0.05]"
        >
          <button
            type="button"
            onclick={() =>
              spotifyStore.playTrack(track, remoteQueue.length === 0 ? fallbackContextUri : undefined)}
            class="flex min-w-0 flex-1 items-center gap-2.5 text-left"
          >
            {#if !ecoHideCovers}
              {#if track.albumImageUrl}
                <img
                  src={cachedCoverUrl(track.albumImageUrl, 32)}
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
            {:else}
              <span class="w-4 shrink-0 text-center text-[10.5px] tabular-nums text-[#6d727e]">
                {idx + 1}
              </span>
            {/if}
            <div class="min-w-0">
              <div class="truncate text-xs text-[#eceef2]">{track.name}</div>
              <div class="truncate text-[11px] text-[#7c818d]">{track.artists.join(", ")}</div>
            </div>
          </button>

          <div class="hidden shrink-0 items-center gap-0.5 group-hover:flex group-focus-within:flex">
            <AddToPlaylistMenu {track} position="up" />
            <button
              type="button"
              onclick={() => void spotifyStore.toggleLikeTrack(track)}
              class="flex h-6 w-6 items-center justify-center rounded transition-colors {spotifyStore.isTrackLiked(track.id)
                ? 'text-[#38d9e8]'
                : 'text-[#8e939f] hover:text-white'}"
              title="Beğen"
              aria-label="Beğen"
            >
              <Icon name={spotifyStore.isTrackLiked(track.id) ? "heart-filled" : "heart"} size={12} />
            </button>
          </div>

          {#if remoteQueue.length > 0}
            <div class="hidden shrink-0 items-center gap-0.5 group-hover:flex group-focus-within:flex">
              {#if idx > 0}
                <button
                  type="button"
                  onclick={() => void handleMove(idx, idx - 1)}
                  class="flex h-5 w-5 items-center justify-center rounded text-[11px] text-[#8e939f] hover:bg-white/[0.09] hover:text-white"
                  title="Yukarı taşı"
                  aria-label="Yukarı taşı"
                >
                  ↑
                </button>
              {/if}
              {#if idx < remoteQueue.length - 1}
                <button
                  type="button"
                  onclick={() => void handleMove(idx, idx + 1)}
                  class="flex h-5 w-5 items-center justify-center rounded text-[11px] text-[#8e939f] hover:bg-white/[0.09] hover:text-white"
                  title="Aşağı taşı"
                  aria-label="Aşağı taşı"
                >
                  ↓
                </button>
              {/if}
              <button
                type="button"
                onclick={() => void handleRemove(idx)}
                class="flex h-5 w-5 items-center justify-center rounded text-[#8e939f] hover:bg-white/[0.09] hover:text-red-300"
                title="Sıradan kaldır"
                aria-label="Sıradan kaldır"
              >
                <Icon name="close" size={10} />
              </button>
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>
