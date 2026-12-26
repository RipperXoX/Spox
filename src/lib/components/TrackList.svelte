<script lang="ts">
  import { cachedCoverUrl, type TrackItem } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { appState } from "../stores/app.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import Icon from "./Icon.svelte";

  type SortKey = "index" | "name" | "album" | "duration";

  interface Props {
    tracks: TrackItem[];
    contextUri?: string;
    playlistId?: string;
    emptyText?: string;
    compactMode?: boolean;
    showFilter?: boolean;
    hasMore?: boolean;
    loadingMore?: boolean;
    onLoadMore?: () => void;
    /** Shown instead of an empty list when the songs could not be loaded. */
    errorText?: string | null;
    onRetry?: () => void;
  }

  let {
    tracks,
    contextUri,
    playlistId,
    emptyText = "Bu listede henüz parça yok.",
    compactMode = false,
    showFilter = false,
    hasMore = false,
    loadingMore = false,
    onLoadMore,
    errorText = null,
    onRetry,
  }: Props = $props();

  const OVERSCAN = 8;
  const rowHeight = $derived(compactMode || appState.layout === "compact" ? 44 : 52);

  let viewportEl = $state<HTMLDivElement | null>(null);
  let scrollTop = $state(0);
  let viewportHeight = $state(520);

  let filterText = $state("");
  let sortKey = $state<SortKey>("index");
  let sortAsc = $state(true);
  let dragFromIdx = $state<number | null>(null);
  let dragOverIdx = $state<number | null>(null);

  const canDragReorder = $derived(Boolean(playlistId) && sortKey === "index" && !filterText.trim());

  // Right-click / ••• context menu state
  let menuTrack = $state<TrackItem | null>(null);
  /// Row of that song in `tracks`. It may be in the list more than once.
  let menuIndex = $state(-1);
  let menuX = $state(0);
  let menuY = $state(0);
  let showPlaylistSub = $state(false);

  const displayedTracks = $derived.by(() => {
    const q = filterText.trim().toLowerCase();
    let list = q
      ? tracks.filter(
          (t) =>
            t.name.toLowerCase().includes(q) ||
            t.albumName.toLowerCase().includes(q) ||
            t.artists.some((a) => a.toLowerCase().includes(q))
        )
      : tracks;

    if (sortKey !== "index") {
      list = [...list].sort((a, b) => {
        let cmp = 0;
        if (sortKey === "name") cmp = a.name.localeCompare(b.name, "tr");
        else if (sortKey === "album") cmp = a.albumName.localeCompare(b.albumName, "tr");
        else if (sortKey === "duration") cmp = a.durationMs - b.durationMs;
        return sortAsc ? cmp : -cmp;
      });
    }
    return list;
  });

  const totalHeight = $derived(displayedTracks.length * rowHeight);
  const startIndex = $derived(Math.max(0, Math.floor(scrollTop / rowHeight) - OVERSCAN));
  const visibleCount = $derived(Math.ceil(viewportHeight / rowHeight) + OVERSCAN * 2);
  const endIndex = $derived(Math.min(displayedTracks.length, startIndex + visibleCount));
  const visibleTracks = $derived(displayedTracks.slice(startIndex, endIndex));
  const offsetY = $derived(startIndex * rowHeight);

  $effect(() => {
    const el = viewportEl;
    if (!el) return;
    viewportHeight = el.clientHeight || 520;
    const ro = new ResizeObserver((entries) => {
      const h = entries[0]?.contentRect.height;
      if (h && h > 0) viewportHeight = h;
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  function handleScroll(e: Event) {
    const el = e.currentTarget as HTMLDivElement;
    scrollTop = el.scrollTop;

    // Infinite scroll: proactively prefetch next batch 1400px before reaching the bottom!
    if (
      hasMore &&
      !loadingMore &&
      onLoadMore &&
      !filterText.trim() &&
      el.scrollTop + el.clientHeight >= el.scrollHeight - 1400
    ) {
      onLoadMore();
    }
  }

  function toggleSort(key: SortKey) {
    if (sortKey === key) {
      if (key === "index") return;
      sortAsc = !sortAsc;
    } else {
      sortKey = key;
      sortAsc = true;
    }
  }

  let prevFilterText = "";
  let prevSortKey: SortKey = "index";
  let prevSortAsc = true;
  $effect(() => {
    const f = filterText;
    const s = sortKey;
    const a = sortAsc;
    if (f === prevFilterText && s === prevSortKey && a === prevSortAsc) return;
    prevFilterText = f;
    prevSortKey = s;
    prevSortAsc = a;
    scrollTop = 0;
    if (viewportEl) {
      viewportEl.scrollTop = 0;
    }
  });

  $effect(() => {
    if (!menuTrack) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        closeMenu();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  function openMenu(track: TrackItem, row: number, x: number, y: number) {
    menuIndex = displayedTracks === tracks ? row : tracks.indexOf(track);
    const maxW = typeof window !== "undefined" ? window.innerWidth - 240 : x;
    const maxH = typeof window !== "undefined" ? window.innerHeight - 360 : y;
    menuTrack = track;
    menuX = Math.max(12, Math.min(x, maxW));
    menuY = Math.max(12, Math.min(y, maxH));
    showPlaylistSub = false;
  }

  function closeMenu() {
    menuTrack = null;
    showPlaylistSub = false;
  }

  async function copySpotifyLink(track: TrackItem) {
    const url = `https://open.spotify.com/track/${track.id}`;
    try {
      await navigator.clipboard.writeText(url);
      spotifyStore.showToast("Spotify bağlantısı kopyalandı");
    } catch {
      // ignore
    }
    closeMenu();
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
    {#if errorText}
      <p class="text-[#b7bcc6]">{errorText.replace(/^Error: /, "")}</p>
      {#if onRetry}
        <button
          type="button"
          onclick={onRetry}
          class="mt-3 rounded-xl bg-white/[0.06] px-4 py-1.5 text-xs text-[#eceef2] transition-colors hover:bg-white/[0.1]"
        >
          Tekrar Dene
        </button>
      {/if}
    {:else}
      {emptyText}
    {/if}
  </div>
{:else}
  <div class="flex min-h-0 flex-1 flex-col">
    {#if showFilter && !compactMode}
      <div class="mb-3 flex shrink-0 items-center justify-between gap-2">
        <div class="flex w-64 items-center gap-2 rounded-xl bg-[#131418] px-3 py-1.5 ring-1 ring-white/[0.06] focus-within:ring-white/[0.16]">
          <Icon name="search" size={13} class="text-[#727783]" />
          <input
            type="text"
            bind:value={filterText}
            placeholder="Liste içinde ara..."
            class="w-full bg-transparent text-xs text-[#eceef2] placeholder-[#656a75] outline-none"
          />
          {#if filterText}
            <button
              type="button"
              onclick={() => (filterText = "")}
              class="text-[#727783] hover:text-white"
              aria-label="Filtreyi temizle"
            >
              <Icon name="close" size={11} />
            </button>
          {/if}
        </div>

        {#if filterText.trim()}
          <span class="text-[11px] text-[#787d89]">{displayedTracks.length} sonuç</span>
        {/if}
      </div>
    {/if}

    <div
      class="grid shrink-0 grid-cols-[2.25rem_1fr_1fr_7.25rem] lg:grid-cols-[2.25rem_minmax(0,1.25fr)_minmax(0,0.85fr)_minmax(0,0.55fr)_7.25rem] gap-3 border-b border-white/[0.06] px-3 pb-2 text-[11px] text-[#6d727e]"
    >
      <button type="button" onclick={() => toggleSort("index")} class="text-center hover:text-[#eceef2]">
        #
      </button>
      <button type="button" onclick={() => toggleSort("name")} class="text-left hover:text-[#eceef2]">
        Parça {sortKey === "name" ? (sortAsc ? "↑" : "↓") : ""}
      </button>
      <button type="button" onclick={() => toggleSort("album")} class="hidden text-left hover:text-[#eceef2] sm:block">
        Albüm {sortKey === "album" ? (sortAsc ? "↑" : "↓") : ""}
      </button>
      <span class="hidden text-left lg:block">Ekleyen</span>
      <button type="button" onclick={() => toggleSort("duration")} class="text-right hover:text-[#eceef2]">
        Süre {sortKey === "duration" ? (sortAsc ? "↑" : "↓") : ""}
      </button>
    </div>

    <div
      bind:this={viewportEl}
      onscroll={handleScroll}
      style="overflow-anchor: none;"
      class="spox-track-scroll min-h-0 flex-1 overflow-y-auto pt-1"
    >
      <div class="relative w-full" style="height: {totalHeight}px;">
        {#if displayedTracks.length === 0 && filterText.trim()}
          <div class="py-10 text-center text-xs text-[#727783]">
            “{filterText.trim()}” ile eşleşen parça bulunamadı{hasMore ? " (henüz yüklenmemiş parçalar hariç)" : ""}.
          </div>
        {:else}
        <div class="absolute inset-x-0 top-0" style="transform: translateY({offsetY}px);">
          {#each visibleTracks as track, idx (track.id + ":" + (startIndex + idx))}
            {@const absoluteIndex = startIndex + idx}
            {@const isCurrent = spotifyStore.playback?.track?.uri === track.uri}
            {@const liked = spotifyStore.isTrackLiked(track.id)}
            {@const downloaded = spotifyStore.isTrackDownloaded(track.id)}
            {@const downloading = spotifyStore.isTrackDownloading(track.id)}
            <div
              role="row"
              tabindex="0"
              draggable="true"
              ondragstart={(e) => {
                e.dataTransfer?.setData("application/x-spox-track", JSON.stringify(track));
                if (canDragReorder) {
                  dragFromIdx = absoluteIndex;
                  if (e.dataTransfer) e.dataTransfer.effectAllowed = "copyMove";
                } else if (e.dataTransfer) {
                  e.dataTransfer.effectAllowed = "copy";
                }
              }}
              ondragover={(e) => {
                if (canDragReorder && dragFromIdx !== null && dragFromIdx !== absoluteIndex) {
                  e.preventDefault();
                  dragOverIdx = absoluteIndex;
                }
              }}
              ondragleave={() => {
                if (dragOverIdx === absoluteIndex) dragOverIdx = null;
              }}
              ondrop={(e) => {
                if (canDragReorder && playlistId && dragFromIdx !== null && dragFromIdx !== absoluteIndex) {
                  e.preventDefault();
                  const from = dragFromIdx;
                  dragFromIdx = null;
                  dragOverIdx = null;
                  void spotifyStore.reorderPlaylistTrack(playlistId, from, absoluteIndex);
                }
              }}
              ondragend={() => {
                dragFromIdx = null;
                dragOverIdx = null;
              }}
              onclick={() => spotifyStore.playTrack(track, contextUri)}
              onkeydown={(e) => {
                if (e.target === e.currentTarget && e.key === "Enter") {
                  void spotifyStore.playTrack(track, contextUri);
                }
              }}
              oncontextmenu={(e) => {
                e.preventDefault();
                openMenu(track, absoluteIndex, e.clientX, e.clientY);
              }}
              style="height: {rowHeight}px;"
              class="group grid w-full cursor-pointer grid-cols-[2.25rem_1fr_1fr_7.25rem] lg:grid-cols-[2.25rem_minmax(0,1.25fr)_minmax(0,0.85fr)_minmax(0,0.55fr)_7.25rem] items-center gap-3 rounded-xl px-3 text-left text-[13px] transition-colors hover:bg-white/[0.045] {isCurrent
                ? 'bg-white/[0.06]'
                : ''} {dragOverIdx !== absoluteIndex
                ? ''
                : (dragFromIdx ?? 0) < absoluteIndex
                  ? 'border-b-2 border-[#38d9e8]'
                  : 'border-t-2 border-[#38d9e8]'}"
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
                {#if !(appState.ecoMode && appState.ecoHideRowCovers)}
                  {#if track.albumImageUrl}
                    <img
                      src={cachedCoverUrl(track.albumImageUrl, 32)}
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
                {/if}

                <div class="min-w-0">
                  <div class="truncate font-normal {isCurrent ? 'text-[#2ec26b]' : 'text-[#eceef2]'}">
                    {track.name}
                  </div>
                  <div class="truncate text-[11.5px] text-[#878c98]">
                    {#if track.artistUris && track.artistUris.length > 0}
                      {#each track.artists as artistName, aIdx (artistName + aIdx)}
                        {@const aUri = track.artistUris[aIdx]}
                        {#if aUri}
                          <button
                            type="button"
                            onclick={(e) => {
                              e.stopPropagation();
                              tabsStore.openArtistTab({ uri: aUri, name: artistName });
                            }}
                            class="hover:text-[#eceef2] hover:underline"
                          >
                            {artistName}
                          </button>
                        {:else}
                          <span>{artistName}</span>
                        {/if}
                        {#if aIdx < track.artists.length - 1}
                          <span>, </span>
                        {/if}
                      {/each}
                    {:else}
                      {track.artists.join(", ")}
                    {/if}
                  </div>
                </div>
              </div>

              {#if track.albumUri}
                <button
                  type="button"
                  onclick={(e) => {
                    e.stopPropagation();
                    if (track.albumUri) {
                      tabsStore.openAlbumTab({ uri: track.albumUri, name: track.albumName });
                    }
                  }}
                  class="hidden truncate text-left text-[12px] text-[#7c818d] hover:text-[#eceef2] hover:underline sm:block"
                >
                  {track.albumName}
                </button>
              {:else}
                <span class="hidden truncate text-[12px] text-[#7c818d] sm:block">
                  {track.albumName}
                </span>
              {/if}

              <div class="hidden min-w-0 lg:block">
                {#if track.addedBy}
                  {@const adderId = track.addedById ?? track.addedBy}
                  {@const adderName =
                    adderId === spotifyStore.user?.id || track.addedBy === spotifyStore.user?.id
                      ? (spotifyStore.user?.displayName ?? track.addedBy)
                      : track.addedBy}
                  <button
                    type="button"
                    onclick={(e) => {
                      e.stopPropagation();
                      if (adderId === spotifyStore.user?.id) {
                        tabsStore.openTab({ id: "profile", title: "Profil", kind: "profile" });
                      } else {
                        tabsStore.openUserProfileTab({ id: adderId, name: adderName });
                      }
                    }}
                    class="max-w-full truncate text-left text-[12px] text-[#8e939f] transition-colors hover:text-[#38d9e8] hover:underline"
                    title={`${adderName} profilini görüntüle`}
                  >
                    {adderName}
                  </button>
                {/if}
              </div>

              <div class="flex items-center justify-end gap-1">
                <button
                  type="button"
                  disabled={downloading}
                  onclick={(e) => {
                    e.stopPropagation();
                    void spotifyStore.downloadTrack(track);
                  }}
                  class="flex h-6 w-6 items-center justify-center rounded-md transition-opacity disabled:opacity-60 {downloaded
                    ? 'text-[#38d9e8] opacity-100'
                    : downloading
                      ? 'animate-pulse text-[#5eead4] opacity-100'
                      : 'text-[#7c818d] opacity-0 hover:bg-white/[0.08] hover:text-white group-hover:opacity-100'}"
                  title={downloaded
                    ? "Önbelleğe indirildi (düşük güç)"
                    : downloading
                      ? "İndiriliyor..."
                      : "İndir (Önbelleğe Al)"}
                  aria-label="İndir"
                >
                  <Icon name={downloaded ? "check" : "download"} size={13} />
                </button>

                <button
                  type="button"
                  onclick={(e) => {
                    e.stopPropagation();
                    void spotifyStore.toggleLikeTrack(track);
                  }}
                  class="flex h-6 w-6 items-center justify-center rounded-md transition-opacity {liked
                    ? 'text-[#2ec26b] opacity-100'
                    : 'text-[#7c818d] opacity-0 hover:text-white group-hover:opacity-100'}"
                  title={liked ? "Beğenilenlerden çıkar" : "Beğen"}
                  aria-label="Beğen"
                >
                  <Icon name={liked ? "heart-filled" : "heart"} size={13} />
                </button>

                <AddToPlaylistMenu
                  {track}
                  position="down"
                  triggerClass="flex h-6 w-6 items-center justify-center rounded-md text-[#7c818d] opacity-0 transition-opacity hover:bg-white/[0.08] hover:text-white group-hover:opacity-100"
                />

                <span class="w-9 text-right text-[11.5px] tabular-nums text-[#727783]">
                  {formatDuration(track.durationMs)}
                </span>

                <button
                  type="button"
                  onclick={(e) => {
                    e.stopPropagation();
                    openMenu(track, absoluteIndex, e.clientX, e.clientY);
                  }}
                  class="flex h-6 w-6 items-center justify-center rounded-md text-[#7c818d] opacity-0 hover:bg-white/[0.08] hover:text-white group-hover:opacity-100"
                  title="Seçenekler"
                  aria-label="Parça seçenekleri"
                >
                  <Icon name="more" size={13} />
                </button>
              </div>
            </div>
          {/each}
        </div>
        {/if}
      </div>

      {#if hasMore && !filterText.trim()}
        <div class="flex justify-center py-4">
          <button
            type="button"
            disabled={loadingMore}
            onclick={() => onLoadMore?.()}
            class="rounded-xl bg-white/[0.05] px-4 py-1.5 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white disabled:opacity-50"
          >
            {loadingMore ? "Daha fazla yükleniyor..." : "Daha Fazla Yükle"}
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}

{#if menuTrack}
  {@const activeMenuTrack = menuTrack}
  {@const liked = spotifyStore.isTrackLiked(activeMenuTrack.id)}
  <div
    class="fixed inset-0 z-50"
    role="presentation"
    onclick={closeMenu}
    oncontextmenu={(e) => {
      e.preventDefault();
      closeMenu();
    }}
  >
    <div
      class="fixed max-h-[calc(100vh-24px)] w-56 overflow-y-auto rounded-2xl bg-[#202228] p-1.5 text-[12.5px] shadow-[0_16px_44px_rgba(0,0,0,0.55)] ring-1 ring-white/[0.08]"
      style="left: {menuX}px; top: {menuY}px;"
      role="menu"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.key === "Escape" && closeMenu()}
    >
      <div class="truncate px-2.5 py-1.5 text-[11px] font-medium text-[#7c818d]">
        {activeMenuTrack.name}
      </div>

      <button
        type="button"
        onclick={() => {
          void spotifyStore.playTrack(activeMenuTrack, contextUri);
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#eceef2] hover:bg-white/[0.07]"
      >
        <Icon name="play" size={13} />
        <span>Oynat</span>
      </button>

      <button
        type="button"
        onclick={() => {
          void spotifyStore.enqueueTrack(activeMenuTrack);
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <Icon name="queue" size={13} />
        <span>Sıraya Ekle</span>
      </button>

      <button
        type="button"
        onclick={() => {
          void spotifyStore.startRadioForSeed(activeMenuTrack.uri, activeMenuTrack.name);
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <Icon name="podcast" size={13} />
        <span>Şarkı Radyosuna Git</span>
      </button>

      <button
        type="button"
        onclick={() => {
          void spotifyStore.toggleLikeTrack(activeMenuTrack);
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <Icon name={liked ? "heart-filled" : "heart"} size={13} class={liked ? "text-[#2ec26b]" : ""} />
        <span>{liked ? "Beğenilenlerden Çıkar" : "Beğenilenlere Ekle"}</span>
      </button>

      <button
        type="button"
        onclick={() => {
          showPlaylistSub = !showPlaylistSub;
          if (showPlaylistSub && typeof window !== "undefined") {
            menuY = Math.max(12, Math.min(menuY, window.innerHeight - 480));
          }
        }}
        class="flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <span class="flex items-center gap-2.5">
          <Icon name="list-plus" size={13} />
          <span>Çalma Listesine Ekle</span>
        </span>
        <Icon name="chevron-down" size={12} class={showPlaylistSub ? "rotate-180" : ""} />
      </button>

      {#if showPlaylistSub}
        <div class="my-1 max-h-40 space-y-0.5 overflow-y-auto rounded-xl bg-black/20 p-1">
          {#each spotifyStore.editablePlaylists as pl (pl.id)}
            <button
              type="button"
              onclick={() => {
                void spotifyStore.addToPlaylist(pl.id, pl.name, activeMenuTrack);
                closeMenu();
              }}
              class="block w-full truncate rounded-lg px-2 py-1.5 text-left text-[11.5px] text-[#b7bcc6] hover:bg-white/[0.08] hover:text-white"
            >
              {pl.name}
            </button>
          {/each}
        </div>
      {/if}

      {#if playlistId}
        <button
          type="button"
          onclick={() => {
            if (playlistId && menuIndex >= 0) {
              void spotifyStore.removeFromPlaylist(playlistId, activeMenuTrack, menuIndex);
            }
            closeMenu();
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-red-300/90 hover:bg-red-500/10"
        >
          <Icon name="close" size={13} />
          <span>Bu Listeden Çıkar</span>
        </button>
      {/if}

      <button
        type="button"
        onclick={() => {
          const t = activeMenuTrack;
          closeMenu();
          void spotifyStore.downloadTrack(t);
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <Icon name="download" size={13} />
        <span>İndir (Önbelleğe Al)</span>
      </button>

      {#if activeMenuTrack.artistUris?.[0]}
        <button
          type="button"
          onclick={() => {
            const uri = activeMenuTrack.artistUris?.[0];
            if (uri) {
              tabsStore.openArtistTab({ uri, name: activeMenuTrack.artists[0] ?? "Sanatçı" });
            }
            closeMenu();
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
        >
          <Icon name="music" size={13} />
          <span>Sanatçıya Git</span>
        </button>
      {/if}

      {#if activeMenuTrack.albumUri}
        <button
          type="button"
          onclick={() => {
            if (activeMenuTrack.albumUri) {
              tabsStore.openAlbumTab({ uri: activeMenuTrack.albumUri, name: activeMenuTrack.albumName });
            }
            closeMenu();
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
        >
          <Icon name="music" size={13} />
          <span>Albüme Git</span>
        </button>
      {/if}

      {#if playlistId}
        {#if menuIndex > 0}
          <button
            type="button"
            onclick={() => {
              if (playlistId) {
                void spotifyStore.reorderPlaylistTrack(playlistId, menuIndex, menuIndex - 1);
              }
              closeMenu();
            }}
            class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
          >
            <Icon name="swap" size={13} />
            <span>Yukarı Taşı</span>
          </button>
        {/if}
        {#if menuIndex >= 0 && menuIndex < tracks.length - 1}
          <button
            type="button"
            onclick={() => {
              if (playlistId) {
                void spotifyStore.reorderPlaylistTrack(playlistId, menuIndex, menuIndex + 1);
              }
              closeMenu();
            }}
            class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
          >
            <Icon name="swap" size={13} />
            <span>Aşağı Taşı</span>
          </button>
        {/if}
      {/if}

      <div class="my-1 h-px bg-white/[0.06]"></div>

      <button
        type="button"
        onclick={() => void copySpotifyLink(activeMenuTrack)}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#b7bcc6] hover:bg-white/[0.07] hover:text-white"
      >
        <Icon name="link" size={13} />
        <span>Spotify Bağlantısını Kopyala</span>
      </button>
    </div>
  </div>
{/if}
