<script lang="ts">
  import { itemMenu } from "../itemMenu.svelte";
  import { errorMessage } from "../errorMessage";
  import { t } from "../i18n";
  import { fileSize } from "../format";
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
  import { downloadsStore } from "../stores/downloads.svelte";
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
  const progress = $derived(downloadsStore.downloadProgress);

  const LIMIT_PRESETS = [
    { mb: 1024, label: "1 GB" },
    { mb: 2048, label: "2 GB" },
    { mb: 5120, label: "5 GB" },
    { mb: 10240, label: "10 GB" },
    { mb: 20480, label: "20 GB" },
    { mb: 51200, label: "50 GB" },
  ];

  // Songs that finish while the page is open count right away.
  const isMissing = (i: DownloadsState["items"][number]) =>
    i.missing && !downloadsStore.downloadedIds[i.track.id];
  const readyItems = $derived(stateData.items.filter((i) => !isMissing(i)));
  const missingTracks = $derived(stateData.items.filter(isMissing).map((i) => i.track));

  async function handleDownloadMissing() {
    await downloadsStore.downloadTrackList(missingTracks);
    await refresh();
  }

  async function refresh() {
    loading = true;
    try {
      stateData = await getDownloadsState();
      downloadsStore.downloadedIds = Object.fromEntries(
        stateData.items.filter((i) => !i.missing).map((i) => [i.track.id, true])
      );
      if (stateData.items.length > 0) {
        void downloadsStore.syncDownloadedPlaylistsFromCache();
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
      spotifyStore.showToast(t("Önbellek limiti {0} GB yapıldı", applied / 1024));
    } catch (e) {
      spotifyStore.showToast(t("Limit güncellenemedi: {0}", errorMessage(e)));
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
    const next = { ...downloadsStore.downloadedIds };
    delete next[trackId];
    downloadsStore.downloadedIds = next;
    spotifyStore.showToast(t("İndirilenlerden kaldırıldı"));
  }

  async function handleClearAll() {
    if (busyClear || stateData.items.length === 0) return;
    busyClear = true;
    try {
      await clearAllDownloads();
      stateData = { ...stateData, items: [], totalBytes: 0 };
      downloadsStore.downloadedIds = {};
      spotifyStore.showToast(t("Tüm indirilen ses önbelleği temizlendi"));
    } finally {
      busyClear = false;
      confirmingClear = false;
    }
  }

  const usedPct = $derived.by(() => {
    const cap = Math.max(1, stateData.limitMb * 1024 * 1024);
    return Math.min(100, Math.round((stateData.totalBytes / cap) * 100));
  });

  const downloadedPlaylistCards = $derived(downloadsStore.downloadedPlaylistCards);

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
      <div class="text-[11px] font-medium uppercase tracking-wider text-muted">
        {t("Düşük Güç & Çevrimdışı Önbellek")}
      </div>
      <h1 class="mt-0.5 text-2xl font-semibold tracking-tight text-ink">{t("İndirilenler")}</h1>
      <p class="mt-1 text-xs text-muted">
        {t("Şifreli yerel önbellekteki parçalar ağ kullanmadan doğrudan diskten çalar ve pil tasarrufu sağlar.")}
      </p>
    </div>

    <div class="flex flex-wrap items-center justify-end gap-2">
      {#if !confirmingClear}
        <button
          type="button"
          onclick={() => void refresh()}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.09] hover:text-white"
        >
          <Icon name="refresh" size={13} />
          <span>{t("Yenile")}</span>
        </button>
      {/if}
      {#if stateData.items.length > 0 && confirmingClear}
        <span role="status" class="text-xs text-red-200">
          {t("{0} parça ({1}) silinsin mi?", stateData.items.length, fileSize(stateData.totalBytes))}
        </span>
        <button
          type="button"
          disabled={busyClear}
          onclick={() => void handleClearAll()}
          class="rounded-xl bg-red-500 px-3 py-1.5 text-xs font-medium text-white transition-colors hover:bg-red-400 disabled:opacity-50"
        >
          {busyClear ? t("Siliniyor...") : t("Hepsini sil")}
        </button>
        <!-- Covers the place of the first button, so a double click cancels instead of deleting. -->
        <button
          type="button"
          disabled={busyClear}
          onclick={() => (confirmingClear = false)}
          class="min-w-28 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.09] hover:text-white disabled:opacity-50"
        >
          {t("Vazgeç")}
        </button>
      {:else if stateData.items.length > 0}
        <button
          type="button"
          onclick={() => (confirmingClear = true)}
          class="inline-flex items-center gap-1.5 rounded-xl bg-red-500/12 px-3 py-1.5 text-xs text-red-300 ring-1 ring-red-400/20 transition-colors hover:bg-red-500/20"
        >
          <span>{t("Tümünü Temizle")}</span>
        </button>
      {/if}
    </div>
  </div>

  <!-- Storage & Download Preferences Card -->
  <div class="mb-8">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <div class="text-xs font-medium text-ink">
          {t("Kullanılan Önbellek:")} <span class="text-accent-soft">{fileSize(stateData.totalBytes)}</span>
          <span class="text-muted"> / {stateData.limitMb / 1024} GB</span>
        </div>
        <div class="mt-0.5 text-[11px] text-muted">
          {t("{0} parça önbellekte hazır", readyItems.length)}
        </div>
      </div>

      <div class="flex gap-1 rounded-xl bg-page p-1">
        {#each LIMIT_PRESETS as p (p.mb)}
          <button
            type="button"
            disabled={busyLimit}
            onclick={() => void handleLimitChange(p.mb)}
            class="rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors disabled:opacity-50 {stateData.limitMb === p.mb
              ? 'bg-accent/18 text-accent-soft ring-1 ring-accent/45'
              : 'text-muted hover:text-soft'}"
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

    <div class="mt-3.5 flex flex-wrap items-center gap-4 border-t border-white/[0.05] pt-3 text-xs text-dim">
      <label class="flex cursor-pointer items-center gap-2">
        <input
          type="checkbox"
          checked={appState.downloadIncludeLyrics}
          onchange={() => appState.toggleDownloadIncludeLyrics()}
          class="h-3.5 w-3.5 accent-accent"
        />
        <span>{t("Şarkı sözlerini de indir (çevrimdışı sözler)")}</span>
      </label>
      <label class="flex cursor-pointer items-center gap-2">
        <input
          type="checkbox"
          checked={appState.downloadIncludeCovers}
          onchange={() => appState.toggleDownloadIncludeCovers()}
          class="h-3.5 w-3.5 accent-accent"
        />
        <span>{t("Albüm kapaklarını da önbelleğe al")}</span>
      </label>
    </div>
  </div>

  {#if missingTracks.length > 0}
    <div
      role="status"
      class="mb-5 flex flex-wrap items-center justify-between gap-3 rounded-xl bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200 ring-1 ring-amber-400/20"
    >
      <span>
        {t("{0} parçanın seçili kalitede dosyası yok. Bu parçalar çalarken internetten iner.", missingTracks.length)}
      </span>
      <button
        type="button"
        disabled={progress !== null}
        onclick={() => void handleDownloadMissing()}
        class="shrink-0 rounded-lg bg-amber-400/20 px-2.5 py-1 text-[11px] font-medium text-amber-100 transition-colors hover:bg-amber-400/30 disabled:opacity-50"
      >
        {progress ? t("İndiriliyor...") : t("Yeniden İndir")}
      </button>
    </div>
  {/if}

  {#if progress}
    <div class="mb-5 rounded-2xl bg-accent/10 p-3.5 ring-1 ring-accent/30">
      <div class="flex items-center justify-between gap-3 text-xs text-ink">
        <span dir="auto" class="min-w-0 flex-1 truncate">{t("İndiriliyor:")} <strong>{progress.trackName}</strong></span>
        <span class="shrink-0 tabular-nums text-accent-soft">{progress.current} / {progress.total}</span>
        <button
          type="button"
          onclick={() => downloadsStore.stopDownloads()}
          class="shrink-0 rounded-lg bg-white/[0.08] px-2.5 py-1 text-[11px] font-medium text-ink transition-colors hover:bg-white/[0.14]"
        >
          {t("Durdur")}
        </button>
      </div>
      <div class="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
        <div
          class="h-full rounded-full bg-accent transition-all duration-200"
          style="width: {Math.round((progress.current / Math.max(1, progress.total)) * 100)}%;"
        ></div>
      </div>
    </div>
  {/if}

  {#if downloadedPlaylistCards.length > 0}
    <section class="mb-6">
      <div class="mb-3">
        <h2 class="text-[14px] font-semibold tracking-tight text-ink">
          {t("İndirilen Çalma Listeleri ({0})", downloadedPlaylistCards.length)}
        </h2>
        <p class="text-[11px] text-muted">{t("Çevrimdışı önbelleğe alınmış listelerin")}</p>
      </div>
      <div class="spox-grid grid grid-cols-[repeat(auto-fill,minmax(124px,1fr))] gap-x-5 gap-y-6">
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
            oncontextmenu={(e) => itemMenu.show(e, { ...pl, kind: "playlist" })}
            class="spox-cover-card group flex min-w-0 flex-col text-start"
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
            <div dir="auto" class="truncate text-[12.5px] font-medium text-ink">{pl.name}</div>
            <div dir="auto" class="mt-0.5 truncate text-[11px] text-accent-soft">
              {t("{0} parça", pl.complete ? pl.readyCount : `${pl.readyCount} / ${pl.total}`)}
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  {#if loading && stateData.items.length === 0}
    <div class="flex h-40 items-center justify-center text-xs text-muted">
      {t("İndirilenler yükleniyor...")}
    </div>
  {:else if stateData.items.length === 0}
    <div class="flex h-48 flex-col items-center justify-center text-center">
      <Icon name="download" size={24} class="mb-2 text-faint" />
      <div class="text-sm font-medium text-soft">{t("Henüz indirilen parça yok")}</div>
      <p class="mt-1 max-w-sm text-xs text-muted">
        {t("Herhangi bir çalma listesinde veya albümde \"Tümünü İndir\" butonuna basarak ya da parça menüsünden \"İndir\" seçerek düşük güç önbelleğine alabilirsiniz.")}
      </p>
    </div>
  {:else}
    <div class="-mx-2.5 space-y-0.5">
      {#each stateData.items as item (item.track.id)}
        {@const active = spotifyStore.playback?.track?.uri === item.track.uri}
        {@const liked = spotifyStore.isTrackLiked(item.track.id)}
        <div class="group flex items-center gap-3 rounded-xl px-2.5 py-2 transition-colors hover:bg-white/[0.05]">
          <button
            type="button"
            onclick={() => void spotifyStore.playTrack(item.track)}
            oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: item.track })}
            class="flex min-w-0 flex-1 items-center gap-3 text-start"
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
              <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-faint">
                <Icon name="music" size={14} />
              </div>
            {/if}
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span dir="auto" class="truncate text-[13px] font-medium {active ? 'text-accent' : 'text-ink'}">
                  {item.track.name}
                </span>
                {#if isMissing(item)}
                  <span class="shrink-0 rounded-full bg-amber-400/15 px-1.5 py-0.5 text-[9.5px] font-medium text-amber-200">
                    {t("Dosya yok")}
                  </span>
                {/if}
                {#if item.hasLyrics}
                  <span class="shrink-0 rounded-full bg-accent/12 px-1.5 py-0.5 text-[9.5px] font-medium text-accent-soft">
                    {t("Sözler")}
                  </span>
                {/if}
              </div>
              <div dir="auto" class="truncate text-[11.5px] text-muted">
                {item.track.artists.join(", ")}
                {#if item.track.albumName}
                  <span class="opacity-50"> • </span>{item.track.albumName}
                {/if}
              </div>
            </div>
          </button>

          <span class="hidden shrink-0 text-[11px] tabular-nums text-faint sm:inline">
            {isMissing(item) ? "" : fileSize(item.fileSizeBytes)}
          </span>

          <div class="flex shrink-0 items-center gap-1">
            {#if item.track.artistUris?.[0]}
              <button
                type="button"
                onclick={() =>
                  tabsStore.openArtistTab({
                    uri: item.track.artistUris![0],
                    name: item.track.artists[0] ?? t("Sanatçı"),
                  })}
                class="hidden rounded-lg px-2 py-1 text-[11px] text-mid opacity-0 transition-opacity group-hover:opacity-100 hover:bg-white/[0.07] hover:text-white md:inline-block"
              >
                {t("Sanatçı")}
              </button>
            {/if}
            <AddToPlaylistMenu
              tracks={[item.track]}
              position="up"
              triggerClass="opacity-0 group-hover:opacity-100"
            />
            <button
              type="button"
              onclick={() => void spotifyStore.toggleLikeTrack(item.track)}
              class="flex h-7 w-7 items-center justify-center rounded-lg transition-colors {liked
                ? 'text-accent'
                : 'text-muted opacity-0 group-hover:opacity-100 hover:text-white'}"
              title={t("Beğen")}
            >
              <Icon name={liked ? "heart-filled" : "heart"} size={14} />
            </button>
            <button
              type="button"
              onclick={() => void handleRemove(item.track.id)}
              class="flex h-7 w-7 items-center justify-center rounded-lg text-muted opacity-0 transition-opacity group-hover:opacity-100 hover:bg-red-500/15 hover:text-red-300"
              title={t("İndirilenlerden kaldır")}
              aria-label={t("Kaldır")}
            >
              <Icon name="close" size={13} />
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>
