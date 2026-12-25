<script lang="ts">
  import { onMount } from "svelte";
  import {
    cachedCoverUrl,
    clearAllDownloads,
    getDownloadsState,
    listenDownloadProgress,
    removeDownloadedTrack,
    setAudioCacheLimitMb,
    type DownloadsState,
  } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  let stateData = $state<DownloadsState>({ items: [], totalBytes: 0, limitMb: 1024 });
  let loading = $state(true);
  let busyLimit = $state(false);
  let busyClear = $state(false);
  let confirmingClear = $state(false);
  const progress = $derived(spotifyStore.downloadProgress);

  const LIMIT_PRESETS = [
    { mb: 512, label: "512 MB" },
    { mb: 1024, label: "1 GB" },
    { mb: 2048, label: "2 GB" },
    { mb: 5120, label: "5 GB" },
  ];

  // Songs that finish while the page is open count right away.
  const isMissing = (i: DownloadsState["items"][number]) =>
    i.missing && !spotifyStore.downloadedIds[i.track.id];
  const readyItems = $derived(stateData.items.filter((i) => !isMissing(i)));
  const missingTracks = $derived(stateData.items.filter(isMissing).map((i) => i.track));

  async function handleDownloadMissing() {
    await spotifyStore.downloadTrackList(missingTracks);
    await refresh();
  }

  async function refresh() {
    loading = true;
    try {
      stateData = await getDownloadsState();
      spotifyStore.downloadedIds = Object.fromEntries(
        stateData.items.filter((i) => !i.missing).map((i) => [i.track.id, true])
      );
      if (stateData.items.length > 0) {
        void spotifyStore.syncDownloadedPlaylistsFromCache();
      }
    } catch {
      // ignore
    } finally {
      loading = false;
    }
  }

  async function handleLimitChange(mb: number) {
    if (busyLimit || stateData.limitMb === mb) return;
    busyLimit = true;
    try {
      const applied = await setAudioCacheLimitMb(mb);
      stateData = { ...stateData, limitMb: applied };
      spotifyStore.showToast(`Önbellek limiti ${applied >= 1024 ? `${applied / 1024} GB` : `${applied} MB`} yapıldı`);
    } catch (e) {
      spotifyStore.showToast(`Limit güncellenemedi: ${String(e)}`);
    } finally {
      busyLimit = false;
    }
  }

  async function handleRemove(trackId: string) {
    stateData = {
      ...stateData,
      items: stateData.items.filter((i) => i.track.id !== trackId),
    };
    await removeDownloadedTrack(trackId);
    const next = { ...spotifyStore.downloadedIds };
    delete next[trackId];
    spotifyStore.downloadedIds = next;
    spotifyStore.showToast("İndirilenlerden kaldırıldı");
  }

  async function handleClearAll() {
    if (busyClear || stateData.items.length === 0) return;
    busyClear = true;
    try {
      await clearAllDownloads();
      stateData = { ...stateData, items: [], totalBytes: 0 };
      spotifyStore.downloadedIds = {};
      spotifyStore.showToast("Tüm indirilen ses önbelleği temizlendi");
    } finally {
      busyClear = false;
      confirmingClear = false;
    }
  }

  function formatMb(bytes: number): string {
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  const usedPct = $derived.by(() => {
    const cap = Math.max(1, stateData.limitMb * 1024 * 1024);
    return Math.min(100, Math.round((stateData.totalBytes / cap) * 100));
  });

  const downloadedPlaylistCards = $derived.by(() => {
    const downloadedSet = new Set(readyItems.map((i) => i.track.id));
    if (downloadedSet.size === 0) return [];
    const byId = new Map<
      string,
      {
        id: string;
        uri: string;
        name: string;
        ownerName: string;
        imageUrl: string | null;
        mosaicUrls?: string[];
        readyCount: number;
        updatedAt: number;
      }
    >();

    for (const snap of Object.values(spotifyStore.downloadedPlaylists)) {
      const readyCount = snap.trackIds.filter((id) => downloadedSet.has(id)).length;
      if (readyCount > 0) {
        byId.set(snap.id, { ...snap, readyCount });
      }
    }

    for (const pl of spotifyStore.playlists) {
      if (byId.has(pl.id)) continue;
      const tracks = spotifyStore.playlistTracks[pl.id];
      if (!tracks) continue;
      const readyCount = tracks.filter((t) => downloadedSet.has(t.id)).length;
      if (readyCount > 0) {
        byId.set(pl.id, {
          id: pl.id,
          uri: pl.uri,
          name: pl.name,
          ownerName: pl.ownerName,
          imageUrl: pl.imageUrl,
          mosaicUrls: pl.mosaicUrls,
          readyCount,
          updatedAt: 0,
        });
      }
    }

    return Array.from(byId.values()).sort(
      (a, b) => b.readyCount - a.readyCount || b.updatedAt - a.updatedAt
    );
  });

  onMount(() => {
    void refresh();
    let unlisten: (() => void) | null = null;
    void listenDownloadProgress((p) => {
      if (!p.active) void refresh();
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  });
</script>

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <div class="mb-5 flex flex-wrap items-end justify-between gap-4">
    <div>
      <div class="text-[11px] font-medium uppercase tracking-wider text-[#7d828e]">
        Düşük Güç & Çevrimdışı Önbellek
      </div>
      <h1 class="mt-0.5 text-2xl font-semibold tracking-tight text-[#eceef2]">İndirilenler</h1>
      <p class="mt-1 text-xs text-[#7d828e]">
        Şifreli yerel önbellekteki parçalar ağ kullanmadan doğrudan diskten çalar ve pil tasarrufu sağlar.
      </p>
    </div>

    <div class="flex flex-wrap items-center justify-end gap-2">
      {#if !confirmingClear}
        <button
          type="button"
          onclick={() => void refresh()}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white"
        >
          <Icon name="refresh" size={13} />
          <span>Yenile</span>
        </button>
      {/if}
      {#if stateData.items.length > 0 && confirmingClear}
        <span role="status" class="text-xs text-red-200">
          {stateData.items.length} parça ({formatMb(stateData.totalBytes)}) silinsin mi?
        </span>
        <button
          type="button"
          disabled={busyClear}
          onclick={() => void handleClearAll()}
          class="rounded-xl bg-red-500 px-3 py-1.5 text-xs font-medium text-white transition-colors hover:bg-red-400 disabled:opacity-50"
        >
          {busyClear ? "Siliniyor..." : "Hepsini sil"}
        </button>
        <!-- Covers the place of the first button, so a double click cancels instead of deleting. -->
        <button
          type="button"
          disabled={busyClear}
          onclick={() => (confirmingClear = false)}
          class="min-w-28 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white disabled:opacity-50"
        >
          Vazgeç
        </button>
      {:else if stateData.items.length > 0}
        <button
          type="button"
          onclick={() => (confirmingClear = true)}
          class="inline-flex items-center gap-1.5 rounded-xl bg-red-500/12 px-3 py-1.5 text-xs text-red-300 ring-1 ring-red-400/20 transition-colors hover:bg-red-500/20"
        >
          <span>Tümünü Temizle</span>
        </button>
      {/if}
    </div>
  </div>

  <!-- Storage & Download Preferences Card -->
  <div class="mb-6 rounded-2xl bg-white/[0.03] p-4 ring-1 ring-white/[0.06]">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <div class="text-xs font-medium text-[#eceef2]">
          Kullanılan Önbellek: <span class="text-[#5eead4]">{formatMb(stateData.totalBytes)}</span>
          <span class="text-[#787d89]"> / {stateData.limitMb >= 1024 ? `${stateData.limitMb / 1024} GB` : `${stateData.limitMb} MB`}</span>
        </div>
        <div class="mt-0.5 text-[11px] text-[#787d89]">
          {readyItems.length} parça önbellekte hazır
        </div>
      </div>

      <div class="flex gap-1 rounded-xl bg-[#111214] p-1">
        {#each LIMIT_PRESETS as p (p.mb)}
          <button
            type="button"
            disabled={busyLimit}
            onclick={() => void handleLimitChange(p.mb)}
            class="rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors disabled:opacity-50 {stateData.limitMb === p.mb
              ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
              : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
          >
            {p.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="mt-3 h-1.5 w-full overflow-hidden rounded-full bg-white/[0.07]">
      <div
        class="h-full rounded-full transition-all duration-300"
        style="width: {usedPct}%; background: linear-gradient(90deg, var(--spox-accent, #38d9e8), var(--spox-accent-soft, #5eead4));"
      ></div>
    </div>

    <div class="mt-3.5 flex flex-wrap items-center gap-4 border-t border-white/[0.05] pt-3 text-xs text-[#b7bcc6]">
      <label class="flex cursor-pointer items-center gap-2">
        <input
          type="checkbox"
          checked={appState.downloadIncludeLyrics}
          onchange={() => appState.toggleDownloadIncludeLyrics()}
          class="h-3.5 w-3.5 accent-[#38d9e8]"
        />
        <span>Şarkı sözlerini de indir (çevrimdışı sözler)</span>
      </label>
      <label class="flex cursor-pointer items-center gap-2">
        <input
          type="checkbox"
          checked={appState.downloadIncludeCovers}
          onchange={() => appState.toggleDownloadIncludeCovers()}
          class="h-3.5 w-3.5 accent-[#38d9e8]"
        />
        <span>Albüm kapaklarını da önbelleğe al</span>
      </label>
    </div>
  </div>

  {#if missingTracks.length > 0}
    <div
      role="status"
      class="mb-5 flex flex-wrap items-center justify-between gap-3 rounded-xl bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200 ring-1 ring-amber-400/20"
    >
      <span>
        {missingTracks.length} parçanın seçili kalitede dosyası yok. Bu parçalar çalarken internetten iner.
      </span>
      <button
        type="button"
        disabled={progress !== null}
        onclick={() => void handleDownloadMissing()}
        class="shrink-0 rounded-lg bg-amber-400/20 px-2.5 py-1 text-[11px] font-medium text-amber-100 transition-colors hover:bg-amber-400/30 disabled:opacity-50"
      >
        {progress ? "İndiriliyor..." : "Yeniden İndir"}
      </button>
    </div>
  {/if}

  {#if progress}
    <div class="mb-5 rounded-2xl bg-[#38d9e8]/10 p-3.5 ring-1 ring-[#38d9e8]/30">
      <div class="flex items-center justify-between gap-3 text-xs text-[#eceef2]">
        <span class="min-w-0 flex-1 truncate">İndiriliyor: <strong>{progress.trackName}</strong></span>
        <span class="shrink-0 tabular-nums text-[#5eead4]">{progress.current} / {progress.total}</span>
        <button
          type="button"
          onclick={() => spotifyStore.stopDownloads()}
          class="shrink-0 rounded-lg bg-white/[0.08] px-2.5 py-1 text-[11px] font-medium text-[#eceef2] transition-colors hover:bg-white/[0.14]"
        >
          Durdur
        </button>
      </div>
      <div class="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
        <div
          class="h-full rounded-full bg-[#38d9e8] transition-all duration-200"
          style="width: {Math.round((progress.current / Math.max(1, progress.total)) * 100)}%;"
        ></div>
      </div>
    </div>
  {/if}

  {#if downloadedPlaylistCards.length > 0}
    <section class="mb-6">
      <div class="mb-3">
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          İndirilen Çalma Listeleri ({downloadedPlaylistCards.length})
        </h2>
        <p class="text-[11px] text-[#787d89]">Çevrimdışı önbelleğe alınmış listelerin</p>
      </div>
      <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
        {#each downloadedPlaylistCards as pl (pl.id)}
          <button
            type="button"
            onclick={() =>
              tabsStore.openPlaylistTab({
                id: pl.id,
                uri: pl.uri,
                name: pl.name,
                ownerName: pl.ownerName,
              })}
            class="group flex flex-col rounded-2xl bg-[#16181d] p-3 text-left ring-1 ring-white/[0.06] transition-all hover:-translate-y-0.5 hover:bg-[#1c1f26]"
          >
            <div class="mb-2.5 aspect-square w-full overflow-hidden rounded-xl">
              <PlaylistCover
                imageUrl={pl.imageUrl}
                mosaicUrls={pl.mosaicUrls}
                alt={pl.name}
                sizeClass="h-full w-full"
                roundedClass="rounded-xl"
                iconSize={22}
              />
            </div>
            <div class="truncate text-[12.5px] font-medium text-[#eceef2]">{pl.name}</div>
            <div class="mt-0.5 truncate text-[11px] text-[#5eead4]">
              {pl.readyCount} parça indirildi
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  {#if loading && stateData.items.length === 0}
    <div class="flex h-40 items-center justify-center text-xs text-[#7d828e]">
      İndirilenler yükleniyor...
    </div>
  {:else if stateData.items.length === 0}
    <div class="flex h-48 flex-col items-center justify-center rounded-2xl bg-white/[0.02] text-center ring-1 ring-white/[0.05]">
      <Icon name="download" size={24} class="mb-2 text-[#6d727e]" />
      <div class="text-sm font-medium text-[#d5d8e0]">Henüz indirilen parça yok</div>
      <p class="mt-1 max-w-sm text-xs text-[#7d828e]">
        Herhangi bir çalma listesinde veya albümde "Tümünü İndir" butonuna basarak ya da parça menüsünden "İndir" seçerek düşük güç önbelleğine alabilirsiniz.
      </p>
    </div>
  {:else}
    <div class="space-y-1">
      {#each stateData.items as item (item.track.id)}
        {@const active = spotifyStore.playback?.track?.uri === item.track.uri}
        {@const liked = spotifyStore.isTrackLiked(item.track.id)}
        <div class="group flex items-center gap-3 rounded-xl px-2.5 py-2 transition-colors hover:bg-white/[0.05]">
          <button
            type="button"
            onclick={() => void spotifyStore.playTrack(item.track)}
            class="flex min-w-0 flex-1 items-center gap-3 text-left"
          >
            {#if appState.ecoMode && appState.ecoHideRowCovers}
              <!-- Eco draws no row covers -->
            {:else if item.track.albumImageUrl}
              <img
                src={cachedCoverUrl(item.track.albumImageUrl, 40)}
                alt={item.track.albumName}
                loading="lazy"
                decoding="async"
                class="h-10 w-10 shrink-0 rounded-lg object-cover bg-white/[0.05]"
              />
            {:else}
              <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                <Icon name="music" size={14} />
              </div>
            {/if}
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span class="truncate text-[13px] font-medium {active ? 'text-[#38d9e8]' : 'text-[#eceef2]'}">
                  {item.track.name}
                </span>
                {#if isMissing(item)}
                  <span class="shrink-0 rounded-full bg-amber-400/15 px-1.5 py-0.5 text-[9.5px] font-medium text-amber-200">
                    Dosya yok
                  </span>
                {/if}
                {#if item.hasLyrics}
                  <span class="shrink-0 rounded-full bg-[#38d9e8]/12 px-1.5 py-0.5 text-[9.5px] font-medium text-[#5eead4]">
                    Sözler
                  </span>
                {/if}
              </div>
              <div class="truncate text-[11.5px] text-[#7d828e]">
                {item.track.artists.join(", ")}
                {#if item.track.albumName}
                  <span class="opacity-50"> • </span>{item.track.albumName}
                {/if}
              </div>
            </div>
          </button>

          <span class="hidden shrink-0 text-[11px] tabular-nums text-[#6d727e] sm:inline">
            {isMissing(item) ? "" : formatMb(item.fileSizeBytes)}
          </span>

          <div class="flex shrink-0 items-center gap-1">
            {#if item.track.artistUris?.[0]}
              <button
                type="button"
                onclick={() =>
                  tabsStore.openArtistTab({
                    uri: item.track.artistUris![0],
                    name: item.track.artists[0] ?? "Sanatçı",
                  })}
                class="hidden rounded-lg px-2 py-1 text-[11px] text-[#8e939f] opacity-0 transition-opacity group-hover:opacity-100 hover:bg-white/[0.07] hover:text-white md:inline-block"
              >
                Sanatçı
              </button>
            {/if}
            <AddToPlaylistMenu
              track={item.track}
              position="up"
              triggerClass="opacity-0 group-hover:opacity-100"
            />
            <button
              type="button"
              onclick={() => void spotifyStore.toggleLikeTrack(item.track)}
              class="flex h-7 w-7 items-center justify-center rounded-lg transition-colors {liked
                ? 'text-[#38d9e8]'
                : 'text-[#7c818d] opacity-0 group-hover:opacity-100 hover:text-white'}"
              title="Beğen"
            >
              <Icon name={liked ? "heart-filled" : "heart"} size={14} />
            </button>
            <button
              type="button"
              onclick={() => void handleRemove(item.track.id)}
              class="flex h-7 w-7 items-center justify-center rounded-lg text-[#7c818d] opacity-0 transition-opacity group-hover:opacity-100 hover:bg-red-500/15 hover:text-red-300"
              title="İndirilenlerden kaldır"
              aria-label="Kaldır"
            >
              <Icon name="close" size={13} />
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>
