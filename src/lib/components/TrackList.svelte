<script lang="ts">
  import { locale, t } from "../i18n";
  import { cachedCoverUrl, type TrackItem } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { appState } from "../stores/app.svelte";
  import { inOrder, orderOf, setOrder, type SortKey } from "../trackOrder.svelte";
  import { TrackSelection } from "../trackSelection.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    tracks: TrackItem[];
    contextUri?: string;
    playlistId?: string;
    emptyText?: string;
    compactMode?: boolean;
    showFilter?: boolean;
    /** Songs without an address of their own that still play one after the other. */
    playAsShown?: boolean;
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
    emptyText = t("Bu listede henüz parça yok."),
    compactMode = false,
    showFilter = false,
    playAsShown = false,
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
  // A list without an address of its own, such as search results, forgets its order with the page.
  let ownOrder = $state.raw<{ key: SortKey; asc: boolean }>({ key: "index", asc: true });
  const order = $derived(contextUri ? orderOf(contextUri) : ownOrder);
  const sortKey = $derived(order.key);
  const sortAsc = $derived(order.asc);
  const hasDates = $derived(tracks.some((t) => t.addedAt));

  const selection = new TrackSelection();
  let pointerInside = false;
  let rootEl = $state<HTMLDivElement | null>(null);
  /// The song that is being moved, and the place it would get.
  let dragFromIdx = $state<number | null>(null);
  let dragToIdx = $state<number | null>(null);
  /// Several songs do not make room for themselves. A line shows where they go.
  let dragsSeveral = $state(false);

  const canDragReorder = $derived(Boolean(playlistId) && sortKey === "index" && !filterText.trim());
  const slideRows = $derived(
    !appState.calm && !matchMedia("(prefers-reduced-motion: reduce)").matches
  );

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

    return inOrder(list, order);
  });

  // Only the whole list can be sorted. Stops when a page brings nothing new.
  let loadedForSort = -1;
  $effect(() => {
    if (sortKey === "index" || !hasMore || loadingMore || tracks.length === loadedForSort) return;
    loadedForSort = tracks.length;
    onLoadMore?.();
  });

  $effect(() => selection.keepOnly(tracks));

  function play(track: TrackItem) {
    selection.clear();
    const asShown = playAsShown || sortKey !== "index";
    void spotifyStore.playTrack(track, contextUri, 0, asShown ? displayedTracks : undefined);
  }

  function onRowClick(e: MouseEvent, track: TrackItem) {
    if (e.ctrlKey || e.metaKey) selection.toggle(track);
    else if (e.shiftKey) selection.extendTo(track, displayedTracks);
    else play(track);
  }

  $effect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest("input, textarea, [contenteditable]")) return;
      if (e.key === "Escape" && selection.size > 0 && !menuTrack) {
        e.preventDefault();
        selection.clear();
      } else if (
        (e.ctrlKey || e.metaKey) &&
        e.key.toLowerCase() === "a" &&
        (pointerInside || rootEl?.contains(target))
      ) {
        e.preventDefault();
        selection.all(displayedTracks);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  /// The picked songs when the row is one of them, else only that row. In the order on screen.
  function songsWith(track: TrackItem): TrackItem[] {
    return selection.has(track) ? selection.in(displayedTracks) : [track];
  }

  /// The places of the songs in the list itself.
  const rowsOf = (songs: TrackItem[]) => songs.map((song) => tracks.indexOf(song)).filter((row) => row >= 0);

  /// Takes the songs out of the selection to do something with them.
  function picked(): TrackItem[] {
    const songs = selection.in(displayedTracks);
    selection.clear();
    return songs;
  }

  function removeSongs(songs: TrackItem[]) {
    if (playlistId) void spotifyStore.removeFromPlaylist(playlistId, rowsOf(songs));
    selection.clear();
  }

  /// "3 gün önce", and the date for what is older than a week.
  function addedLabel(at: number): string {
    const days = Math.floor((Date.now() - at) / 86_400_000);
    if (days < 1) return t("Bugün");
    if (days < 8) return new Intl.RelativeTimeFormat(locale, { numeric: "auto" }).format(-days, "day");
    const date = new Date(at);
    const year = date.getFullYear() === new Date().getFullYear() ? undefined : "numeric";
    return date.toLocaleDateString(locale, { day: "numeric", month: "short", year });
  }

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

  /// The other songs make room while one is dragged over them.
  function shiftOf(row: number): number {
    if (dragFromIdx === null || dragToIdx === null || dragsSeveral) return 0;
    if (row === dragFromIdx) return (dragToIdx - dragFromIdx) * rowHeight;
    if (row > dragFromIdx && row <= dragToIdx) return -rowHeight;
    if (row < dragFromIdx && row >= dragToIdx) return rowHeight;
    return 0;
  }

  /// Counted from the pointer, because the rows below it are moving.
  function placeUnder(e: DragEvent): number {
    const el = e.currentTarget as HTMLElement;
    const y = e.clientY - el.getBoundingClientRect().top;
    return Math.max(0, Math.min(displayedTracks.length - 1, Math.floor(y / rowHeight)));
  }

  function startDrag(e: DragEvent, track: TrackItem, row: number) {
    const songs = songsWith(track);
    endDrag();
    if (!e.dataTransfer) return;
    e.dataTransfer.setData("application/x-spox-track", JSON.stringify(songs));
    e.dataTransfer.effectAllowed = canDragReorder ? "copyMove" : "copy";
    if (songs.length > 1) {
      const label = document.createElement("div");
      label.textContent = t("{0} şarkı", songs.length);
      label.className = "fixed -top-20 left-0 rounded-xl bg-[#38d9e8] px-3 py-1.5 text-xs font-semibold text-[#111214]";
      document.body.append(label);
      e.dataTransfer.setDragImage(label, -12, 0);
      setTimeout(() => label.remove());
    }
    if (canDragReorder) {
      dragFromIdx = row;
      dragsSeveral = songs.length > 1;
    }
  }

  function endDrag() {
    dragsSeveral = false;
    dragFromIdx = null;
    dragToIdx = null;
  }

  function onSongDragOver(e: DragEvent) {
    if (!canDragReorder || dragFromIdx === null) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    dragToIdx = placeUnder(e);
  }

  function onSongDrop(e: DragEvent) {
    if (!canDragReorder || !playlistId || dragFromIdx === null) return;
    e.preventDefault();
    const from = dragFromIdx;
    const to = placeUnder(e);
    endDrag();
    if (from === to) return;
    const rows = rowsOf(songsWith(displayedTracks[from]));
    void spotifyStore.reorderPlaylistTracks(playlistId, rows, to, to > from);
  }

  $effect(() => {
    if (dragFromIdx === null) return;
    // Scrolling far takes the dragged row out of the page, and its "dragend" with it. The mouse
    // only reports moves again once the drag is over.
    const onMove = (e: PointerEvent) => {
      if (e.buttons === 0) endDrag();
    };
    window.addEventListener("pointermove", onMove);
    return () => window.removeEventListener("pointermove", onMove);
  });

  function toggleSort(key: SortKey) {
    // Someone who sorts by date looks for the new ones.
    const next = { key, asc: sortKey === key ? !sortAsc : key !== "added" };
    if (contextUri) setOrder(contextUri, key === "index" ? { key, asc: true } : next);
    else ownOrder = key === "index" ? { key, asc: true } : next;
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
      spotifyStore.showToast(t("Spotify bağlantısı kopyalandı"));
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
          {t("Tekrar Dene")}
        </button>
      {/if}
    {:else}
      {emptyText}
    {/if}
  </div>
{:else}
  <div
    bind:this={rootEl}
    role="presentation"
    class="relative flex min-h-0 flex-1 flex-col"
    onpointerenter={() => (pointerInside = true)}
    onpointerleave={() => (pointerInside = false)}
  >
    {#if showFilter && !compactMode}
      <div class="mb-3 flex shrink-0 items-center justify-between gap-2">
        <div class="flex w-64 items-center gap-2 rounded-xl bg-[#131418] px-3 py-1.5 ring-1 ring-white/[0.06] focus-within:ring-white/[0.16]">
          <Icon name="search" size={13} class="text-[#727783]" />
          <input
            type="text"
            bind:value={filterText}
            placeholder={t("Liste içinde ara...")}
            class="w-full bg-transparent text-xs text-[#eceef2] placeholder-[#656a75] outline-none"
          />
          {#if filterText}
            <button
              type="button"
              onclick={() => (filterText = "")}
              class="text-[#727783] hover:text-white"
              aria-label={t("Filtreyi temizle")}
            >
              <Icon name="close" size={11} />
            </button>
          {/if}
        </div>

        {#if filterText.trim()}
          <span class="text-[11px] text-[#787d89]">{t("{0} sonuç", displayedTracks.length)}</span>
        {:else if sortKey !== "index"}
          <span class="flex items-center gap-2 text-[11px] text-[#787d89]">
            {hasMore && loadingMore ? t("Sıralamak için tamamı yükleniyor…") : t("Bu sırayla çalar")}
            <button type="button" onclick={() => toggleSort("index")} class="text-[#5eead4] hover:text-white">
              {t("Kendi sırasına dön")}
            </button>
          </span>
        {/if}
      </div>
    {/if}

    <div
      class="grid shrink-0 grid-cols-[2.25rem_1fr_1fr_7.25rem] lg:grid-cols-[2.25rem_minmax(0,1.25fr)_minmax(0,0.85fr)_minmax(0,0.55fr)_7.25rem] gap-3 border-b border-white/[0.06] px-3 pb-2 text-[11px] text-[#6d727e]"
    >
      <button type="button" onclick={() => toggleSort("index")} class="text-center hover:text-[#eceef2]">
        #
      </button>
      <span class="flex gap-2">
        <button type="button" onclick={() => toggleSort("name")} class="text-left hover:text-[#eceef2]">
          {t("Parça {0}", sortKey === "name" ? (sortAsc ? "↑" : "↓") : "")}
        </button>
        <button type="button" onclick={() => toggleSort("artist")} class="text-left hover:text-[#eceef2]">
          {t("Sanatçı {0}", sortKey === "artist" ? (sortAsc ? "↑" : "↓") : "")}
        </button>
      </span>
      <button type="button" onclick={() => toggleSort("album")} class="hidden text-left hover:text-[#eceef2] sm:block">
        {t("Albüm {0}", sortKey === "album" ? (sortAsc ? "↑" : "↓") : "")}
      </button>
      {#if hasDates}
        <button type="button" onclick={() => toggleSort("added")} class="hidden text-left hover:text-[#eceef2] lg:block">
          {t("Eklenme {0}", sortKey === "added" ? (sortAsc ? "↑" : "↓") : "")}
        </button>
      {:else}
        <span class="hidden text-left lg:block">{t("Ekleyen")}</span>
      {/if}
      <button type="button" onclick={() => toggleSort("duration")} class="text-right hover:text-[#eceef2]">
        {t("Süre {0}", sortKey === "duration" ? (sortAsc ? "↑" : "↓") : "")}
      </button>
    </div>

    <div
      bind:this={viewportEl}
      onscroll={handleScroll}
      style="overflow-anchor: none;"
      class="spox-track-scroll min-h-0 flex-1 overflow-y-auto pt-1 {selection.size > 0 ? 'pb-16' : ''}"
    >
      <div
        role="presentation"
        class="relative w-full"
        style="height: {totalHeight}px;"
        ondragenter={onSongDragOver}
        ondragover={onSongDragOver}
        ondrop={onSongDrop}
        ondragleave={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) dragToIdx = null;
        }}
      >
        {#if displayedTracks.length === 0 && filterText.trim()}
          <div class="py-10 text-center text-xs text-[#727783]">
            {t("“{0}” ile eşleşen parça bulunamadı{1}.", filterText.trim(), hasMore ? t(" (henüz yüklenmemiş parçalar hariç)") : "")}
          </div>
        {:else}
        <div class="absolute inset-x-0 top-0" style="transform: translateY({offsetY}px);">
          {#each visibleTracks as track, idx (track.id + ":" + (startIndex + idx))}
            {@const absoluteIndex = startIndex + idx}
            {@const isCurrent = spotifyStore.playback?.track?.uri === track.uri}
            {@const selected = selection.has(track)}
            {@const liked = spotifyStore.isTrackLiked(track.id)}
            {@const downloaded = spotifyStore.isTrackDownloaded(track.id)}
            {@const downloading = spotifyStore.isTrackDownloading(track.id)}
            <div
              role="row"
              tabindex="0"
              draggable="true"
              aria-selected={selected}
              ondragstart={(e) => startDrag(e, track, absoluteIndex)}
              onmousedown={(e) => {
                // Shift would mark the text between the two rows.
                if (e.shiftKey) e.preventDefault();
              }}
              ondragend={endDrag}
              onclick={(e) => onRowClick(e, track)}
              onkeydown={(e) => {
                if (e.target === e.currentTarget && e.key === "Enter") {
                  play(track);
                }
              }}
              oncontextmenu={(e) => {
                e.preventDefault();
                openMenu(track, absoluteIndex, e.clientX, e.clientY);
              }}
              style="height: {rowHeight}px; {shiftOf(absoluteIndex)
                ? `transform: translateY(${shiftOf(absoluteIndex)}px);`
                : ''} {dragFromIdx !== null && slideRows
                ? 'transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);'
                : ''}"
              class="group grid w-full cursor-pointer grid-cols-[2.25rem_1fr_1fr_7.25rem] lg:grid-cols-[2.25rem_minmax(0,1.25fr)_minmax(0,0.85fr)_minmax(0,0.55fr)_7.25rem] items-center gap-3 rounded-xl px-3 text-left text-[13px] transition-colors hover:bg-white/[0.045] {selected
                ? 'bg-[#38d9e8]/15'
                : isCurrent
                  ? 'bg-white/[0.06]'
                  : ''} {dragsSeveral && dragToIdx === absoluteIndex && dragFromIdx !== null
                ? dragToIdx > dragFromIdx
                  ? 'shadow-[0_2px_0_#38d9e8]'
                  : 'shadow-[0_-2px_0_#38d9e8]'
                : ''} {dragFromIdx === absoluteIndex
                ? 'opacity-60 ring-1 ring-inset ring-[#38d9e8]/45'
                : ''}"
            >
              <span class="flex items-center justify-center text-[11px] tabular-nums text-[#6d727e]">
                {#if selection.size > 0}
                  <button
                    type="button"
                    onclick={(e) => {
                      e.stopPropagation();
                      selection.toggle(track);
                    }}
                    aria-label={selected ? t("Seçimi kaldır") : t("Seç")}
                    class="flex h-4.5 w-4.5 items-center justify-center rounded-md ring-1 {selected
                      ? 'bg-[#38d9e8] text-[#111214] ring-[#38d9e8]'
                      : 'ring-white/20 hover:ring-white/40'}"
                  >
                    {#if selected}<Icon name="check" size={11} />{/if}
                  </button>
                {:else if isCurrent}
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
                {#if track.addedAt}
                  <div class="truncate text-[12px] text-[#7c818d]" title={new Date(track.addedAt).toLocaleString(locale)}>
                    {addedLabel(track.addedAt)}
                  </div>
                {/if}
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
                        tabsStore.openTab({ id: "profile", title: t("Profil"), kind: "profile" });
                      } else {
                        tabsStore.openUserProfileTab({ id: adderId, name: adderName });
                      }
                    }}
                    class="block max-w-full truncate text-left {track.addedAt ? 'text-[11px]' : 'text-[12px]'} text-[#8e939f] transition-colors hover:text-[#38d9e8] hover:underline"
                    title={t("{0} profilini görüntüle", adderName)}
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
                    ? t("Önbelleğe indirildi (düşük güç)")
                    : downloading
                      ? t("İndiriliyor...")
                      : t("İndir (Önbelleğe Al)")}
                  aria-label={t("İndir")}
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
                  title={liked ? t("Beğenilenlerden çıkar") : t("Beğen")}
                  aria-label={t("Beğen")}
                >
                  <Icon name={liked ? "heart-filled" : "heart"} size={13} />
                </button>

                <AddToPlaylistMenu
                  tracks={[track]}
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
                  title={t("Seçenekler")}
                  aria-label={t("Parça seçenekleri")}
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
            {loadingMore ? t("Daha fazla yükleniyor...") : t("Daha Fazla Yükle")}
          </button>
        </div>
      {/if}
    </div>

    {#if selection.size > 0}
      <div class="pointer-events-none absolute inset-x-2 bottom-3 z-20 flex justify-center">
        <div
          role="toolbar"
          aria-label={t("Seçilen şarkılar")}
          class="spox-pop-enter no-scrollbar pointer-events-auto flex max-w-full items-center gap-0.5 overflow-x-auto rounded-2xl bg-[#202228] p-1.5 text-[12px] shadow-[0_16px_44px_rgba(0,0,0,0.55)] ring-1 ring-white/[0.08]"
        >
          <span class="shrink-0 px-2.5 font-medium text-[#eceef2] tabular-nums">{t("{0} şarkı", selection.size)}</span>
          <button type="button" onclick={() => void spotifyStore.enqueueTracks(picked(), { first: true })} class="flex shrink-0 items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-[#d8dce3] transition-colors hover:bg-white/[0.08] hover:text-white">
            <Icon name="next" size={13} /> {t("Sıradaki çal")}
          </button>
          <button type="button" onclick={() => void spotifyStore.enqueueTracks(picked())} class="flex shrink-0 items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-[#d8dce3] transition-colors hover:bg-white/[0.08] hover:text-white">
            <Icon name="queue" size={13} /> {t("Sıraya ekle")}
          </button>
          <AddToPlaylistMenu
            tracks={selection.in(displayedTracks)}
            position="up"
            triggerLabel="Listeye ekle"
            triggerClass="flex shrink-0 items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-[#d8dce3] transition-colors hover:bg-white/[0.08] hover:text-white"
          />
          <button type="button" onclick={() => void spotifyStore.likeTracks(picked())} class="flex shrink-0 items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-[#d8dce3] transition-colors hover:bg-white/[0.08] hover:text-white">
            <Icon name="heart" size={13} /> {t("Beğen")}
          </button>
          <button type="button" onclick={() => void spotifyStore.downloadTrackList(picked())} class="flex shrink-0 items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-[#d8dce3] transition-colors hover:bg-white/[0.08] hover:text-white">
            <Icon name="download" size={13} /> {t("İndir")}
          </button>
          {#if playlistId}
            <button
              type="button"
              onclick={() => removeSongs(selection.in(displayedTracks))}
              class="flex shrink-0 items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-red-300/90 transition-colors hover:bg-red-500/10"
            >
              <Icon name="close" size={13} /> {t("Çıkar")}
            </button>
          {/if}
          <button
            type="button"
            onclick={() => selection.clear()}
            title={t("Seçimi bırak (Esc)")}
            aria-label={t("Seçimi bırak")}
            class="flex h-7 w-7 shrink-0 items-center justify-center rounded-xl text-[#7c818d] hover:bg-white/[0.08] hover:text-white"
          >
            <Icon name="close" size={12} />
          </button>
        </div>
      </div>
    {/if}
  </div>
{/if}

{#if menuTrack}
  {@const activeMenuTrack = menuTrack}
  {@const menuSongs = songsWith(activeMenuTrack)}
  {@const several = menuSongs.length > 1}
  {@const liked = menuSongs.every((song) => spotifyStore.isTrackLiked(song.id))}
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
        {several ? t("{0} şarkı seçildi", menuSongs.length) : activeMenuTrack.name}
      </div>

      <button
        type="button"
        onclick={() => {
          play(activeMenuTrack);
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#eceef2] hover:bg-white/[0.07]"
      >
        <Icon name="play" size={13} />
        <span>{t("Oynat")}</span>
      </button>

      <button
        type="button"
        onclick={() => {
          void spotifyStore.enqueueTracks(menuSongs, { first: true });
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <Icon name="next" size={13} />
        <span>{t("Sıradaki Çal")}</span>
      </button>

      <button
        type="button"
        onclick={() => {
          void spotifyStore.enqueueTracks(menuSongs);
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <Icon name="queue" size={13} />
        <span>{t("Sıraya Ekle")}</span>
      </button>

      {#if !several}
        <button
          type="button"
          onclick={() => {
            void spotifyStore.startRadioForSeed(activeMenuTrack.uri, activeMenuTrack.name);
            closeMenu();
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
        >
          <Icon name="podcast" size={13} />
          <span>{t("Şarkı Radyosuna Git")}</span>
        </button>
      {/if}

      <button
        type="button"
        onclick={() => {
          void spotifyStore.likeTracks(menuSongs, !liked);
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <Icon name={liked ? "heart-filled" : "heart"} size={13} class={liked ? "text-[#2ec26b]" : ""} />
        <span>{liked ? t("Beğenilenlerden Çıkar") : t("Beğenilenlere Ekle")}</span>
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
          <span>{t("Çalma Listesine Ekle")}</span>
        </span>
        <Icon name="chevron-down" size={12} class={showPlaylistSub ? "rotate-180" : ""} />
      </button>

      {#if showPlaylistSub}
        <div class="my-1 max-h-40 space-y-0.5 overflow-y-auto rounded-xl bg-black/20 p-1">
          {#each spotifyStore.editablePlaylists as pl (pl.id)}
            <button
              type="button"
              onclick={() => {
                void spotifyStore.addToPlaylist(pl.id, pl.name, menuSongs);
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
            removeSongs(menuSongs);
            closeMenu();
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-red-300/90 hover:bg-red-500/10"
        >
          <Icon name="close" size={13} />
          <span>{t("Bu Listeden Çıkar")}</span>
        </button>
      {/if}

      <button
        type="button"
        onclick={() => {
          if (several) void spotifyStore.downloadTrackList(menuSongs);
          else void spotifyStore.downloadTrack(activeMenuTrack);
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <Icon name="download" size={13} />
        <span>{t("İndir (Önbelleğe Al)")}</span>
      </button>

      {#if !several && activeMenuTrack.artistUris?.[0]}
        <button
          type="button"
          onclick={() => {
            const uri = activeMenuTrack.artistUris?.[0];
            if (uri) {
              tabsStore.openArtistTab({ uri, name: activeMenuTrack.artists[0] ?? t("Sanatçı") });
            }
            closeMenu();
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
        >
          <Icon name="music" size={13} />
          <span>{t("Sanatçıya Git")}</span>
        </button>
      {/if}

      {#if !several && activeMenuTrack.albumUri}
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
          <span>{t("Albüme Git")}</span>
        </button>
      {/if}

      {#if playlistId && !several && sortKey === "index"}
        {#if menuIndex > 0}
          <button
            type="button"
            onclick={() => {
              if (playlistId) {
                void spotifyStore.reorderPlaylistTracks(playlistId, [menuIndex], menuIndex - 1, false);
              }
              closeMenu();
            }}
            class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
          >
            <Icon name="swap" size={13} />
            <span>{t("Yukarı Taşı")}</span>
          </button>
        {/if}
        {#if menuIndex >= 0 && menuIndex < tracks.length - 1}
          <button
            type="button"
            onclick={() => {
              if (playlistId) {
                void spotifyStore.reorderPlaylistTracks(playlistId, [menuIndex], menuIndex + 1, true);
              }
              closeMenu();
            }}
            class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
          >
            <Icon name="swap" size={13} />
            <span>{t("Aşağı Taşı")}</span>
          </button>
        {/if}
      {/if}

      <div class="my-1 h-px bg-white/[0.06]"></div>

      <button
        type="button"
        onclick={() => {
          if (several) selection.clear();
          else selection.toggle(activeMenuTrack);
          closeMenu();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d0d4dc] hover:bg-white/[0.07]"
      >
        <Icon name="check" size={13} />
        <span>{several ? t("Seçimi Bırak") : selection.has(activeMenuTrack) ? t("Seçimi Kaldır") : t("Seç")}</span>
      </button>
      {#if !several}
        <button
          type="button"
          onclick={() => void copySpotifyLink(activeMenuTrack)}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#b7bcc6] hover:bg-white/[0.07] hover:text-white"
        >
          <Icon name="link" size={13} />
          <span>{t("Spotify Bağlantısını Kopyala")}</span>
        </button>
      {/if}
    </div>
  </div>
{/if}
