<script lang="ts">
  import { t } from "../i18n";
  import { untrack } from "svelte";
  import {
    cachedCoverUrl,
    clearQueue,
    getQueue,
    moveQueueTrack,
    removeQueueTrack,
    type TrackItem,
  } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { appState } from "../stores/app.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import Icon from "./Icon.svelte";
  import SongRequests from "./SongRequests.svelte";

  let loading = $state(false);
  let remoteQueue = $state.raw<TrackItem[]>([]);
  /// How many songs at the top the user added.
  let queued = $state(0);
  let queueReqSeq = 0;
  const MAX_SHOWN = 20;
  /// Starting a song changes both the song and the queue. One look is enough for both.
  const SETTLE_MS = 300;

  const ecoQueueLimited = $derived(appState.ecoMode && appState.ecoLimitQueue5);
  const ecoHideCovers = $derived(appState.ecoMode && appState.ecoHideRowCovers);

  // If Spotify Web API queue is rate-limited or lags behind librespot, gracefully derive upcoming
  // tracks from the active playback context (playlist / liked songs) even when viewing Lyrics!
  const fullQueue = $derived.by(() => {
    if (remoteQueue.length > 0) return remoteQueue;
    if (spotifyStore.audioEngineMode !== "native" && spotifyStore.officialQueue.length > 0) {
      return spotifyStore.officialQueue.slice(0, MAX_SHOWN);
    }
    const currentUri = spotifyStore.playback?.track?.uri;
    const ctx = spotifyStore.lastContextUri;
    let pool: TrackItem[] = [];

    if (ctx?.startsWith("spotify:playlist:")) {
      const pid = ctx.split(":").pop();
      if (pid) pool = spotifyStore.playlistTracks[pid] ?? [];
    } else if (ctx?.includes(":collection")) {
      pool = spotifyStore.likedTracks;
    }

    if (!currentUri || spotifyStore.shuffle) return [];
    const idx = pool.findIndex((t) => t.uri === currentUri);
    return idx >= 0 ? pool.slice(idx + 1, idx + 1 + MAX_SHOWN) : [];
  });

  const displayQueue = $derived(ecoQueueLimited ? fullQueue.slice(0, 5) : fullQueue);

  async function refresh(byHand = false) {
    if (!spotifyStore.isAuthenticated) return;
    const seq = ++queueReqSeq;
    loading = byHand;
    try {
      const res = await getQueue(spotifyStore.playback?.track?.uri ?? null);
      if (seq === queueReqSeq) {
        remoteQueue = res.queue;
        queued = res.queued;
      }
    } catch {
      if (seq === queueReqSeq) {
        remoteQueue = [];
        queued = 0;
      }
    } finally {
      if (seq === queueReqSeq) {
        loading = false;
      }
    }
  }

  /// Shows the change at once and then what the device really made of it.
  async function changeQueue(next: TrackItem[], nextQueued: number, send: () => Promise<void>) {
    queueReqSeq += 1;
    remoteQueue = next;
    queued = nextQueued;
    try {
      await send();
    } catch (err) {
      spotifyStore.showToast(t("Sıra değiştirilemedi: {0}", errorMessage(err)));
    }
    await refresh();
  }

  function handleMove(from: number, to: number) {
    if (to < 0 || to >= remoteQueue.length || from === to) return;
    const next = [...remoteQueue];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    void changeQueue(next, queued, () => moveQueueTrack(moved.uri, from, to));
  }

  function handleRemove(idx: number) {
    const track = remoteQueue[idx];
    void changeQueue(
      remoteQueue.filter((_, i) => i !== idx),
      idx < queued ? queued - 1 : queued,
      () => removeQueueTrack(track.uri, idx)
    );
  }

  function handleClear() {
    void changeQueue(remoteQueue.slice(queued), 0, clearQueue);
  }

  /// Goes on from this song with the same queue. Only when the device does not take that, the song
  /// is started anew with the list it is in.
  async function play(track: TrackItem, idx: number) {
    if (remoteQueue[idx]?.uri === track.uri) {
      const [before, beforeQueued] = [remoteQueue, queued];
      queueReqSeq += 1;
      const added = remoteQueue.slice(0, Math.min(idx, queued));
      remoteQueue = [...added, ...remoteQueue.slice(idx + 1)];
      queued = added.length + Math.max(0, beforeQueued - idx - 1);
      if (await spotifyStore.playFromQueue(track, idx)) return;
      [remoteQueue, queued] = [before, beforeQueued];
    }
    const ctx = spotifyStore.lastContextUri ?? undefined;
    const id = ctx?.split(":").pop() ?? "";
    const inContext =
      idx >= queued &&
      (track.albumUri === ctx ||
        (ctx?.includes(":collection")
          ? spotifyStore.isTrackLiked(track.id)
          : spotifyStore.playlistTracks[id]?.some((t) => t.uri === track.uri)));
    void spotifyStore.playTrack(track, inContext ? ctx : undefined);
  }

  // The playback is read every few seconds. Only another song may ask for the queue again.
  const playingUri = $derived(spotifyStore.playback?.track?.uri ?? null);

  $effect(() => {
    void spotifyStore.queueVersion;
    const uri = playingUri;
    if (!spotifyStore.isAuthenticated) return;
    untrack(() => {
      // The first song of the queue has started, so it leaves the list at once.
      if (uri && remoteQueue[0]?.uri === uri) {
        remoteQueue = remoteQueue.slice(1);
        queued = Math.max(0, queued - 1);
      }
    });
    const timer = setTimeout(() => void refresh(), SETTLE_MS);
    return () => clearTimeout(timer);
  });
</script>

<div class="flex min-h-0 flex-1 flex-col">
  {#if spotifyStore.playback?.track}
    {@const cur = spotifyStore.playback.track}
    <div class="mb-3">
      <div class="mb-1.5 text-[11px] font-medium text-[#727783]">{t("Şimdi Çalıyor")}</div>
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
        {t("Sıradakiler ({0})", displayQueue.length)}
      </span>
      {#if ecoQueueLimited}
        <span class="rounded bg-[#38d9e8]/12 px-1.5 py-0.5 text-[9.5px] font-medium text-[#38d9e8]">
          Eco • 5
        </span>
      {/if}
    </div>
    <div class="flex items-center gap-2">
      {#if queued > 0}
        <button
          type="button"
          onclick={handleClear}
          class="text-[11px] text-[#7c818d] hover:text-red-300"
          title={t("Sıraya eklediğin şarkıları çıkar")}
        >
          {t("Temizle")}
        </button>
      {/if}
      <button
        type="button"
        onclick={() => void refresh(true)}
        disabled={loading}
        class="text-[11px] text-[#7c818d] hover:text-[#eceef2] disabled:opacity-50"
      >
        {loading ? "..." : t("Yenile")}
      </button>
    </div>
  </div>

  <SongRequests />

  {#if displayQueue.length === 0}
    <div class="flex flex-1 items-center justify-center text-center text-xs text-[#727783]">
      {t("Sırada parça görünmüyor.")}
    </div>
  {:else}
    <div class="spox-page-scroll no-scrollbar min-h-0 flex-1 space-y-0.5 overflow-x-hidden overflow-y-auto">
      {#each displayQueue as track, idx (track.id + ":" + idx)}
        {#if queued > 0 && (idx === 0 || idx === queued)}
          <div class="px-2 pt-1.5 pb-0.5 text-[10.5px] font-medium text-[#727783]">
            {idx === 0 ? t("Senin eklediklerin") : t("Listeden devam")}
          </div>
        {/if}
        <div
          class="group flex w-full items-center gap-2 rounded-xl px-2 py-1.5 transition-colors hover:bg-white/[0.05]"
        >
          <button
            type="button"
            onclick={() => void play(track, idx)}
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
            <AddToPlaylistMenu tracks={[track]} position="up" />
            <button
              type="button"
              onclick={() => void spotifyStore.toggleLikeTrack(track)}
              class="flex h-6 w-6 items-center justify-center rounded transition-colors {spotifyStore.isTrackLiked(track.id)
                ? 'text-[#38d9e8]'
                : 'text-[#8e939f] hover:text-white'}"
              title={t("Beğen")}
              aria-label={t("Beğen")}
            >
              <Icon name={spotifyStore.isTrackLiked(track.id) ? "heart-filled" : "heart"} size={12} />
            </button>
          </div>

          {#if remoteQueue.length > 0}
            <div class="hidden shrink-0 items-center gap-0.5 group-hover:flex group-focus-within:flex">
              {#if idx > 0}
                <button
                  type="button"
                  onclick={() => handleMove(idx, idx - 1)}
                  class="flex h-5 w-5 items-center justify-center rounded text-[11px] text-[#8e939f] hover:bg-white/[0.09] hover:text-white"
                  title={t("Yukarı taşı")}
                  aria-label={t("Yukarı taşı")}
                >
                  ↑
                </button>
              {/if}
              {#if idx < remoteQueue.length - 1}
                <button
                  type="button"
                  onclick={() => handleMove(idx, idx + 1)}
                  class="flex h-5 w-5 items-center justify-center rounded text-[11px] text-[#8e939f] hover:bg-white/[0.09] hover:text-white"
                  title={t("Aşağı taşı")}
                  aria-label={t("Aşağı taşı")}
                >
                  ↓
                </button>
              {/if}
              <button
                type="button"
                onclick={() => handleRemove(idx)}
                class="flex h-5 w-5 items-center justify-center rounded text-[#8e939f] hover:bg-white/[0.09] hover:text-red-300"
                title={t("Sıradan kaldır")}
                aria-label={t("Sıradan kaldır")}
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
