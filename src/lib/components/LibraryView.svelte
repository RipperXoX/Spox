<script lang="ts">
  import { t } from "../i18n";
  import { itemMenu } from "../itemMenu.svelte";
  import { fileSize, timeAgo } from "../format";
  import { onMount } from "svelte";
  import {
    cachedCoverUrl,
    getDownloadsState,
    getFollowedArtists,
    getLocalMusicFolders,
    getSavedAlbums,
    scanLocalMusicFiles,
    setLocalMusicFolders,
    type AlbumSummary,
    type ArtistSummary,
    type DownloadsState,
    type LocalMusicFile,
  } from "../ipc/commands";
  import { PLAYLIST_SORTS, sortPlaylists } from "../playlistOrder";
  import { appState } from "../stores/app.svelte";
  import { blends } from "../stores/blends.svelte";
  import { downloadsStore } from "../stores/downloads.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import PlayingBars from "./PlayingBars.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    onCreatePlaylist: () => void;
  }

  let { onCreatePlaylist }: Props = $props();

  type FilterTab = "all" | "playlists" | "blends" | "albums" | "downloads" | "local" | "recent" | "artists";
  let activeFilter = $state<FilterTab>("all");
  let searchQuery = $state("");
  let downloadsState = $state<DownloadsState | null>(null);
  let followedArtists = $state<ArtistSummary[]>([]);
  let savedAlbums = $state<AlbumSummary[]>([]);
  let localFolders = $state<string[]>([]);
  let localFiles = $state<LocalMusicFile[]>([]);
  let newFolderInput = $state("");
  let localAudioEl = $state<HTMLAudioElement | null>(null);
  let activeLocalFile = $state<LocalMusicFile | null>(null);
  let loadingArtists = $state(false);
  let loadingAlbums = $state(false);
  let loadingLocal = $state(false);

  const normalizedQuery = $derived(searchQuery.trim().toLowerCase());

  const filteredPlaylists = $derived.by(() => {
    const q = normalizedQuery;
    const from =
      activeFilter === "blends" ? spotifyStore.playlists.filter((p) => blends.isBlend(p.id)) : spotifyStore.playlists;
    const list = q
      ? from.filter(
          (p) =>
            p.name.toLowerCase().includes(q) ||
            p.ownerName.toLowerCase().includes(q) ||
            p.description.toLowerCase().includes(q)
        )
      : from;
    return sortPlaylists(list, spotifyStore.playlists, appState.playlistLayout);
  });

  const blendCount = $derived(spotifyStore.playlists.filter((p) => blends.isBlend(p.id)).length);

  const filteredAlbums = $derived.by(() => {
    const q = normalizedQuery;
    if (!q) return savedAlbums;
    return savedAlbums.filter(
      (a) =>
        a.name.toLowerCase().includes(q) ||
        a.artists.some((ar) => ar.toLowerCase().includes(q))
    );
  });

  const filteredDownloads = $derived.by(() => {
    const items = downloadsState?.items ?? [];
    const q = normalizedQuery;
    if (!q) return items;
    return items.filter(
      (d) =>
        d.track.name.toLowerCase().includes(q) ||
        d.track.artists.some((a) => a.toLowerCase().includes(q)) ||
        d.track.albumName.toLowerCase().includes(q)
    );
  });

  const downloadedPlaylistCards = $derived(
    downloadsStore.downloadedPlaylistCards.filter(
      (p) => !normalizedQuery || p.name.toLowerCase().includes(normalizedQuery)
    )
  );

  const filteredArtists = $derived.by(() => {
    const q = normalizedQuery;
    if (!q) return followedArtists;
    return followedArtists.filter((a) => a.name.toLowerCase().includes(q));
  });

  const filteredRecent = $derived.by(() => {
    const q = normalizedQuery;
    if (!q) return spotifyStore.recentTracks;
    return spotifyStore.recentTracks.filter(
      (r) =>
        r.track.name.toLowerCase().includes(q) ||
        r.track.artists.some((a) => a.toLowerCase().includes(q)) ||
        r.track.albumName.toLowerCase().includes(q)
    );
  });

  const filteredLocalFiles = $derived.by(() => {
    const q = normalizedQuery;
    if (!q) return localFiles;
    return localFiles.filter(
      (f) => f.title.toLowerCase().includes(q) || f.artist.toLowerCase().includes(q)
    );
  });

  async function refreshLocalFiles() {
    loadingLocal = true;
    try {
      const [folders, files] = await Promise.all([getLocalMusicFolders(), scanLocalMusicFiles()]);
      localFolders = folders;
      localFiles = files;
    } finally {
      loadingLocal = false;
    }
  }

  async function addLocalFolder() {
    const trimmed = newFolderInput.trim();
    if (!trimmed) return;
    if (!localFolders.includes(trimmed)) {
      localFolders = await setLocalMusicFolders([...localFolders, trimmed]);
    }
    newFolderInput = "";
    await refreshLocalFiles();
    spotifyStore.showToast(t("Yerel müzik klasörü eklendi"));
  }

  async function removeLocalFolder(folder: string) {
    localFolders = await setLocalMusicFolders(localFolders.filter((f) => f !== folder));
    await refreshLocalFiles();
  }

  function playLocalFile(file: LocalMusicFile) {
    if (spotifyStore.playback?.isPlaying) {
      void spotifyStore.pauseExplicit();
    }
    activeLocalFile = file;
    setTimeout(() => {
      if (localAudioEl) {
        localAudioEl.src = file.url;
        void localAudioEl.play().catch(() => {});
      }
    }, 30);
  }

  async function loadSavedAlbums() {
    const all: AlbumSummary[] = [];
    for (let offset = 0; offset < 1000; offset += 50) {
      const page = await getSavedAlbums(50, offset);
      if (page.length === 0) break;
      all.push(...page.filter((a) => !all.some((b) => b.id === a.id)));
      savedAlbums = [...all];
    }
    savedAlbums = all;
  }

  async function loadLibraryExtras() {
    void getDownloadsState()
      .then((st) => {
        downloadsState = st;
      })
      .catch(() => {});

    loadingArtists = true;
    void getFollowedArtists(500)
      .then((list) => {
        followedArtists = list;
      })
      .catch(() => {})
      .finally(() => {
        loadingArtists = false;
      });

    loadingAlbums = true;
    void loadSavedAlbums()
      .catch(() => {})
      .finally(() => {
        loadingAlbums = false;
      });

    void refreshLocalFiles();
  }

  onMount(() => {
    void loadLibraryExtras();
  });
</script>

{#snippet playlistName(playlist: { uri: string; name: string }, size: string)}
  {@const playing = spotifyStore.isFrom(playlist.uri)}
  <div class="flex w-full min-w-0 items-center gap-1.5 {size} font-medium {playing ? 'text-ok' : 'text-ink'}">
    {#if playing}<PlayingBars />{/if}
    <span dir="auto" class="truncate">{playlist.name}</span>
  </div>
{/snippet}

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <!-- Header -->
  <div class="mb-5 flex flex-wrap items-center justify-between gap-3">
    <div>
      <h1 class="text-2xl font-bold tracking-tight text-ink">{t("Kitaplığın")}</h1>
      <p class="mt-0.5 text-xs text-muted">
        {t("Çalma listelerin, indirilenler kütüphanen, beğendiklerin ve takip ettiğin sanatçılar.")}
      </p>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <div class="flex w-56 items-center gap-2 rounded-xl bg-panel px-3 py-1.5 ring-1 ring-white/[0.06] focus-within:ring-white/[0.16]">
        <Icon name="search" size={13} class="text-muted" />
        <input
          type="text"
          bind:value={searchQuery}
          placeholder={t("Kitaplığında ara...")}
          class="w-full bg-transparent text-xs text-ink placeholder-faint outline-none"
        />
        {#if searchQuery}
          <button
            type="button"
            onclick={() => (searchQuery = "")}
            class="text-muted hover:text-white"
            aria-label={t("Aramayı temizle")}
          >
            <Icon name="close" size={11} />
          </button>
        {/if}
      </div>

      <button
        type="button"
        onclick={() => (appState.linkModal = { link: "" })}
        class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.06] px-3 py-1.5 text-xs font-medium text-soft transition-colors hover:bg-white/[0.1]"
      >
        <Icon name="link" size={13} />
        <span>{t("Bağlantıyla Ekle")}</span>
      </button>
      <button
        type="button"
        onclick={onCreatePlaylist}
        class="inline-flex items-center gap-1.5 rounded-xl bg-accent/15 px-3 py-1.5 text-xs font-medium text-accent-soft transition-colors hover:bg-accent/25"
      >
        <Icon name="plus" size={13} />
        <span>{t("Yeni Liste")}</span>
      </button>
    </div>
  </div>

  <!-- Quick-Access Pinned Hubs (Beğenilenler, İndirilenler, Podcastler) -->
  {#if !normalizedQuery && activeFilter === "all"}
    <div class="-mx-3 mb-6 grid grid-cols-1 gap-1 sm:grid-cols-2 2xl:grid-cols-4">
      <div
        role="button"
        tabindex="0"
        onclick={() => tabsStore.openTab({ id: "liked", title: t("Beğenilenler"), kind: "liked" })}
        onkeydown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            tabsStore.openTab({ id: "liked", title: t("Beğenilenler"), kind: "liked" });
          }
        }}
        class="group flex cursor-pointer items-center gap-3 rounded-xl p-3 transition-colors hover:bg-white/[0.05]"
      >
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent/15 text-accent-soft">
          <Icon name="heart-filled" size={18} />
        </div>
        <div class="min-w-0 flex-1">
          <div dir="auto" class="truncate text-[13px] font-semibold text-ink">{t("Beğenilenler")}</div>
          <div dir="auto" class="truncate text-[11px] text-muted">
            {spotifyStore.likedTracks.length > 0
              ? t("{0}{1} parça", spotifyStore.likedTracks.length, spotifyStore.likedHasMore ? "+" : "")
              : t("Beğendiğin parçalar")}
          </div>
        </div>
        <button
          type="button"
          onclick={(e) => {
            e.stopPropagation();
            if (spotifyStore.likedUri) void spotifyStore.playContext(spotifyStore.likedUri, false);
          }}
          class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-accent text-inverse opacity-0 transition-opacity group-hover:opacity-100"
          title={t("Beğenilenleri çal")}
          aria-label={t("Beğenilenleri çal")}
        >
          <Icon name="play" size={13} />
        </button>
      </div>

      <div
        role="button"
        tabindex="0"
        onclick={() => tabsStore.openTab({ id: "downloads", title: t("İndirilenler"), kind: "downloads" })}
        onkeydown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            tabsStore.openTab({ id: "downloads", title: t("İndirilenler"), kind: "downloads" });
          }
        }}
        class="group flex cursor-pointer items-center gap-3 rounded-xl p-3 transition-colors hover:bg-white/[0.05]"
      >
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-300">
          <Icon name="download" size={18} />
        </div>
        <div class="min-w-0 flex-1">
          <div dir="auto" class="truncate text-[13px] font-semibold text-ink">{t("İndirilenler")}</div>
          <div dir="auto" class="truncate text-[11px] text-muted">
            {downloadsState
              ? t("{0} parça • {1}", downloadsState.items.length, fileSize(downloadsState.totalBytes))
              : t("Çevrimdışı önbellek")}
          </div>
        </div>
        <Icon name="chevron-right" size={14} class="shrink-0 text-faint group-hover:text-white" />
      </div>

      <div
        role="button"
        tabindex="0"
        onclick={() => tabsStore.openTab({ id: "podcasts", title: t("Podcastler"), kind: "podcasts" })}
        onkeydown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            tabsStore.openTab({ id: "podcasts", title: t("Podcastler"), kind: "podcasts" });
          }
        }}
        class="group flex cursor-pointer items-center gap-3 rounded-xl p-3 transition-colors hover:bg-white/[0.05]"
      >
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-violet-500/15 text-violet-300">
          <Icon name="podcast" size={18} />
        </div>
        <div class="min-w-0 flex-1">
          <div dir="auto" class="truncate text-[13px] font-semibold text-ink">{t("Podcastler")}</div>
          <div dir="auto" class="line-clamp-2 text-[11px] text-muted">{t("Takip edilen yayınlar")}</div>
        </div>
        <Icon name="chevron-right" size={14} class="shrink-0 text-faint group-hover:text-white" />
      </div>

      <button
        type="button"
        onclick={() => tabsStore.openTab({ id: "smart", title: t("Akıllı Listeler"), kind: "smart" })}
        class="group flex items-center gap-3 rounded-xl p-3 text-start transition-colors hover:bg-white/[0.05]"
      >
        <span class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-amber-500/15 text-amber-300">
          <Icon name="waves" size={18} />
        </span>
        <span class="min-w-0 flex-1">
          <span dir="auto" class="line-clamp-2 text-[13px] font-semibold text-ink">{t("Akıllı Listeler")}</span>
          <span dir="auto" class="line-clamp-2 text-[11px] text-muted">{t("Dinledikçe kendini güncelleyen listeler")}</span>
        </span>
        <Icon name="chevron-right" size={14} class="shrink-0 text-faint group-hover:text-white" />
      </button>
    </div>
  {/if}

  <!-- Filter Pills -->
  <div class="mb-5 flex flex-wrap items-center gap-1.5">
    {#each [
      { id: "all", label: t("Tümü") },
      { id: "playlists", label: t("Çalma Listeleri ({0})", spotifyStore.playlists.length) },
      ...(blendCount > 0 ? [{ id: "blends", label: t("Blend'ler ({0})", blendCount) }] : []),
      { id: "albums", label: t("Albümler ({0})", savedAlbums.length) },
      { id: "downloads", label: t("İndirilenler ({0})", downloadsState?.items.length ?? 0) },
      { id: "local", label: t("Yerel Dosyalar ({0})", localFiles.length) },
      { id: "recent", label: t("Son Çalınanlar ({0})", spotifyStore.recentTracks.length) },
      { id: "artists", label: t("Sanatçılar ({0})", followedArtists.length) },
    ] as tab (tab.id)}
      {@const active = activeFilter === tab.id}
      <button
        type="button"
        onclick={() => (activeFilter = tab.id as FilterTab)}
        class="rounded-xl px-3 py-1.5 text-xs font-medium transition-colors {active
          ? 'bg-accent/18 text-accent-soft ring-1 ring-accent/40'
          : 'bg-white/[0.04] text-mid hover:bg-white/[0.08] hover:text-white'}"
      >
        {tab.label}
      </button>
    {/each}
  </div>

  <!-- Playlists Section -->
  {#if activeFilter === "all" || activeFilter === "playlists" || activeFilter === "blends"}
    <section class="mb-7">
      <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
        <h2 class="text-[17px] font-bold tracking-tight text-ink">
          {activeFilter === "blends"
            ? t("Blend'ler ({0})", filteredPlaylists.length)
            : t("Çalma Listeleri ({0})", filteredPlaylists.length)}
        </h2>
        <div class="flex gap-1 rounded-xl bg-page p-0.5 text-[11px]">
          {#each PLAYLIST_SORTS as s (s.id)}
            <button
              type="button"
              onclick={() => appState.setPlaylistSort(s.id)}
              class="rounded-lg px-2 py-0.5 font-medium transition-colors {appState.playlistSort === s.id
                ? 'bg-accent/18 text-accent-soft'
                : 'text-muted hover:text-soft'}"
              title={s.label}
            >
              {s.short}
            </button>
          {/each}
        </div>
      </div>

      {#if filteredPlaylists.length === 0}
        <div class="px-5 py-8 text-center text-xs text-muted">
          {normalizedQuery ? t("Aramanla eşleşen çalma listesi bulunamadı.") : t("Henüz çalma listen yok.")}
        </div>
      {:else}
        <div class="spox-grid grid grid-cols-[repeat(auto-fill,minmax(124px,1fr))] gap-x-5 gap-y-6">
          {#each filteredPlaylists as pl (pl.id)}
            {@const playing = spotifyStore.isFrom(pl.uri) && Boolean(spotifyStore.playback?.isPlaying)}
            <div
              role="button"
              tabindex="0"
              onclick={() => tabsStore.openPlaylistTab(pl)}
              oncontextmenu={(e) => itemMenu.show(e, { ...pl, kind: "playlist" })}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  tabsStore.openPlaylistTab(pl);
                }
              }}
              class="spox-cover-card group flex min-w-0 cursor-pointer flex-col text-start"
            >
              <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl">
                <PlaylistCover
                  playlistId={pl.id} imageUrl={pl.imageUrl}
                  mosaicUrls={pl.mosaicUrls}
                  alt={pl.name}
                  sizeClass="h-full w-full"
                  roundedClass="rounded-xl"
                  iconSize={22}
                />
                <button
                  type="button"
                  onclick={(e) => {
                    e.stopPropagation();
                    void spotifyStore.playOrPauseContext(pl.uri);
                  }}
                  class="absolute end-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-accent text-inverse opacity-0 shadow-lg transition-all duration-200 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105"
                  title={playing ? t("Duraklat") : t("Listeyi çal")}
                  aria-label={playing ? t("Duraklat") : t("{0} listesini çal", pl.name)}
                >
                  <Icon name={playing ? "pause" : "play"} size={15} />
                </button>
              </div>
              {@render playlistName(pl, "text-[12.5px]")}
              <div class="mt-0.5 flex items-center justify-between gap-1.5 text-[11px] text-muted">
                <span dir="auto" class="truncate">
                  {pl.trackCount > 0 ? t("{0} parça", pl.trackCount) : pl.ownerName}
                </span>
                {#if downloadsStore.isPlaylistFullyDownloaded(pl.id)}
                  <span
                    class="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-accent/15 text-accent-soft"
                    title={t("Tamamı indirildi")}
                  >
                    <Icon name="check" size={9} />
                  </span>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  <!-- Saved Albums Section -->
  {#if activeFilter === "albums" || (activeFilter === "all" && filteredAlbums.length > 0)}
    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between">
        <h2 class="text-[17px] font-bold tracking-tight text-ink">
          {t("Kayıtlı Albümler ({0})", filteredAlbums.length)}
        </h2>
      </div>

      {#if loadingAlbums && filteredAlbums.length === 0}
        <div class="spox-grid grid grid-cols-[repeat(auto-fill,minmax(124px,1fr))] gap-x-5 gap-y-6">
          {#each [1, 2, 3, 4, 5] as s (s)}
            <div class="aspect-square animate-pulse bg-white/[0.04] rounded-xl"></div>
          {/each}
        </div>
      {:else if filteredAlbums.length === 0}
        <div class="px-5 py-8 text-center text-xs text-muted">
          {normalizedQuery ? t("Aramanla eşleşen albüm bulunamadı.") : t("Henüz kaydedilmiş albümün yok.")}
        </div>
      {:else}
        <div class="spox-grid grid grid-cols-[repeat(auto-fill,minmax(124px,1fr))] gap-x-5 gap-y-6">
          {#each filteredAlbums as alb (alb.id)}
            <div
              role="button"
              tabindex="0"
              onclick={() => tabsStore.openAlbumTab({ id: alb.id, uri: alb.uri, name: alb.name })}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "album", uri: alb.uri, name: alb.name })}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  tabsStore.openAlbumTab({ id: alb.id, uri: alb.uri, name: alb.name });
                }
              }}
              class="spox-cover-card group flex min-w-0 cursor-pointer flex-col text-start"
            >
              <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl bg-white/[0.05]">
                {#if alb.imageUrl}
                  <img
                    src={cachedCoverUrl(alb.imageUrl, 200)}
                    alt={alb.name}
                    loading="lazy"
                    decoding="async"
                    class="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.03]"
                  />
                {:else}
                  <div class="flex h-full w-full items-center justify-center text-faint">
                    <Icon name="disc" size={24} />
                  </div>
                {/if}
                <button
                  type="button"
                  onclick={(e) => {
                    e.stopPropagation();
                    void spotifyStore.playContext(alb.uri, false);
                  }}
                  class="absolute end-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-accent text-inverse opacity-0 shadow-lg transition-all duration-200 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105"
                  title={t("Albümü çal")}
                  aria-label={t("{0} albümünü çal", alb.name)}
                >
                  <Icon name="play" size={15} />
                </button>
              </div>
              <div dir="auto" class="truncate text-[12.5px] font-medium text-ink">{alb.name}</div>
              <div dir="auto" class="mt-0.5 truncate text-[11px] text-muted">
                {alb.artists.join(", ")}{alb.releaseDate ? ` • ${alb.releaseDate.slice(0, 4)}` : ""}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  <!-- Downloads Section -->
  {#if activeFilter === "downloads"}
    {#if downloadedPlaylistCards.length > 0}
      <section class="mb-6">
        <div class="mb-3">
          <h2 class="text-[17px] font-bold tracking-tight text-ink">
            {t("İndirilen Çalma Listeleri ({0})", downloadedPlaylistCards.length)}
          </h2>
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
                  playlistId={pl.id} imageUrl={pl.imageUrl}
                  mosaicUrls={pl.mosaicUrls}
                  alt={pl.name}
                  sizeClass="h-full w-full"
                  roundedClass="rounded-xl"
                  iconSize={22}
                />
              </div>
              {@render playlistName(pl, "text-[12.5px]")}
              <div dir="auto" class="mt-0.5 truncate text-[11px] text-accent-soft">
                {t("{0} parça", pl.complete ? pl.readyCount : `${pl.readyCount} / ${pl.total}`)}
              </div>
            </button>
          {/each}
        </div>
      </section>
    {/if}

    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between">
        <h2 class="text-[17px] font-bold tracking-tight text-ink">
          {t("İndirilen Parçalar ({0})", filteredDownloads.length)}
        </h2>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "downloads", title: t("İndirilenler"), kind: "downloads" })}
          class="text-xs text-accent-soft hover:underline"
        >
          {t("Önbellek Yönetimine Git →")}
        </button>
      </div>

      {#if filteredDownloads.length === 0}
        <div class="px-5 py-10 text-center text-xs text-muted">
          {t("Henüz indirilmiş parça yok. Herhangi bir liste veya şarkı satırındaki İndir butonuna tıklayarak çevrimdışı önbelleğe alabilirsin.")}
        </div>
      {:else}
        <div class="-mx-2.5 space-y-0.5">
          {#each filteredDownloads as item (item.track.id)}
            {@const active = spotifyStore.playback?.track?.uri === item.track.uri}
            <button
              type="button"
              onclick={() => void spotifyStore.playTrack(item.track)}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: item.track })}
              class="spox-cv-row flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-start transition-colors hover:bg-white/[0.05]"
            >
              {#if !(appState.ecoMode && appState.ecoHideRowCovers)}
                {#if item.track.albumImageUrl}
                  <img
                    src={cachedCoverUrl(item.track.albumImageUrl, 36)}
                    alt={item.track.albumName}
                    loading="lazy"
                    decoding="async"
                    class="h-9 w-9 shrink-0 rounded-lg object-cover"
                  />
                {:else}
                  <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-faint">
                    <Icon name="music" size={14} />
                  </div>
                {/if}
              {/if}
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span dir="auto" class="truncate text-[13px] font-medium {active ? 'text-accent' : 'text-ink'}">
                    {item.track.name}
                  </span>
                  {#if item.hasLyrics}
                    <span class="shrink-0 rounded bg-accent/12 px-1.5 py-0.5 text-[9.5px] font-medium text-accent-soft">
                      {t("Sözler")}
                    </span>
                  {/if}
                </div>
                <div dir="auto" class="truncate text-[11.5px] text-muted">
                  {item.track.artists.join(", ")} • {item.track.albumName}
                </div>
              </div>
              <span class="shrink-0 text-[11px] tabular-nums text-muted">
                {fileSize(item.fileSizeBytes)}
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  <!-- Local Files Section (100% Offline MP3/FLAC/WAV/OGG) -->
  {#if activeFilter === "local"}
    <section class="mb-7 space-y-4">
      <div class="pb-2">
        <div class="mb-2 flex items-center justify-between gap-2">
          <div class="text-xs font-semibold text-ink">{t("Taranan Müzik Klasörleri (%100 Çevrimdışı)")}</div>
          <button
            type="button"
            disabled={loadingLocal}
            onclick={() => void refreshLocalFiles()}
            class="inline-flex items-center gap-1 rounded-lg bg-white/[0.06] px-2.5 py-1 text-[11px] text-dim hover:bg-white/[0.1] hover:text-white disabled:opacity-50"
          >
            <Icon name="refresh" size={11} />
            <span>{t("Tara")}</span>
          </button>
        </div>

        <div class="flex flex-wrap gap-1.5">
          {#each localFolders as folder (folder)}
            <span class="inline-flex items-center gap-1.5 rounded-lg bg-white/[0.05] px-2.5 py-1 text-[11px] text-dim">
              <span dir="auto" class="max-w-72 truncate">{folder}</span>
              <button
                type="button"
                onclick={() => void removeLocalFolder(folder)}
                class="text-muted hover:text-red-300"
                title={t("Klasörü kaldır")}
              >
                <Icon name="close" size={10} />
              </button>
            </span>
          {/each}
        </div>

        <div class="mt-2.5 flex gap-2">
          <input
            type="text"
            bind:value={newFolderInput}
            placeholder={t("Klasör yolu ekle (örn. C:\\Users\\...\\Music)")}
            onkeydown={(e) => e.key === "Enter" && void addLocalFolder()}
            class="flex-1 rounded-xl bg-page px-3 py-1.5 text-xs text-ink placeholder-faint outline-none ring-1 ring-white/[0.06] focus:ring-accent/45"
          />
          <button
            type="button"
            onclick={() => void addLocalFolder()}
            class="rounded-xl bg-accent/18 px-3 py-1.5 text-xs font-medium text-accent-soft hover:bg-accent/28"
          >
            {t("Ekle")}
          </button>
        </div>
      </div>

      {#if activeLocalFile}
        <div class="rounded-2xl bg-panel p-3 ring-1 ring-accent/30">
          <div class="mb-2 flex items-center justify-between gap-2 text-xs">
            <div class="min-w-0">
              <span class="font-medium text-accent-soft">{activeLocalFile.title}</span>
              <span class="ms-1.5 text-muted">• {activeLocalFile.artist}</span>
            </div>
            <span class="rounded bg-white/[0.06] px-1.5 py-0.5 text-[10px] text-mid">
              {activeLocalFile.ext}
            </span>
          </div>
          <audio bind:this={localAudioEl} controls class="h-8 w-full"></audio>
        </div>
      {/if}

      {#if filteredLocalFiles.length === 0}
        <div class="px-5 py-10 text-center text-xs text-muted">
          {loadingLocal
            ? t("Yerel müzik dosyaları taranıyor...")
            : t("Bu klasörlerde MP3, FLAC, WAV, OGG veya M4A dosyası bulunamadı.")}
        </div>
      {:else}
        <div class="-mx-2.5 space-y-0.5">
          {#each filteredLocalFiles as file (file.id)}
            {@const isPlayingLocal = activeLocalFile?.id === file.id}
            <button
              type="button"
              onclick={() => playLocalFile(file)}
              class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-start transition-colors hover:bg-white/[0.05]"
            >
              <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] {isPlayingLocal ? 'text-accent-soft' : 'text-faint'}">
                <Icon name="music" size={14} />
              </div>
              <div class="min-w-0 flex-1">
                <div dir="auto" class="truncate text-[13px] font-medium {isPlayingLocal ? 'text-accent-soft' : 'text-ink'}">
                  {file.title}
                </div>
                <div dir="auto" class="truncate text-[11.5px] text-muted">{file.artist}</div>
              </div>
              <span class="rounded bg-white/[0.05] px-1.5 py-0.5 text-[10px] text-mid">
                {file.ext}
              </span>
              <span class="shrink-0 text-[11px] tabular-nums text-muted">
                {fileSize(file.sizeBytes)}
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  <!-- Recent Tracks Section -->
  {#if activeFilter === "recent"}
    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between">
        <h2 class="text-[17px] font-bold tracking-tight text-ink">
          {t("Son Çalınan Parçalar ({0})", filteredRecent.length)}
        </h2>
      </div>

      {#if filteredRecent.length === 0}
        <div class="px-5 py-10 text-center text-xs text-muted">
          {normalizedQuery ? t("Aramanla eşleşen son çalınan parça yok.") : t("Henüz çalınan parça kaydı yok.")}
        </div>
      {:else}
        <div class="-mx-2.5 space-y-0.5">
          {#each filteredRecent as entry (entry.track.id + ":" + entry.playedAt)}
            {@const active = spotifyStore.playback?.track?.uri === entry.track.uri}
            <button
              type="button"
              onclick={() => void spotifyStore.playTrack(entry.track, entry.contextUri ?? undefined)}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: entry.track }, {
                play: () => void spotifyStore.playTrack(entry.track, entry.contextUri ?? undefined),
              })}
              class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-start transition-colors hover:bg-white/[0.05]"
            >
              {#if !(appState.ecoMode && appState.ecoHideRowCovers)}
                {#if entry.track.albumImageUrl}
                  <img
                    src={cachedCoverUrl(entry.track.albumImageUrl, 36)}
                    alt={entry.track.albumName}
                    loading="lazy"
                    decoding="async"
                    class="h-9 w-9 shrink-0 rounded-lg object-cover"
                  />
                {:else}
                  <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-faint">
                    <Icon name="music" size={14} />
                  </div>
                {/if}
              {/if}
              <div class="min-w-0 flex-1">
                <div dir="auto" class="truncate text-[13px] font-medium {active ? 'text-accent' : 'text-ink'}">
                  {entry.track.name}
                </div>
                <div dir="auto" class="truncate text-[11.5px] text-muted">
                  {entry.track.artists.join(", ")} • {entry.track.albumName}
                </div>
              </div>
              <span class="shrink-0 text-[11px] text-muted">
                {timeAgo(entry.playedAt)}
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  <!-- Followed Artists Section -->
  {#if activeFilter === "all" || activeFilter === "artists"}
    <section>
      <div class="mb-3 flex items-center justify-between">
        <h2 class="text-[17px] font-bold tracking-tight text-ink">
          {t("Takip Edilen Sanatçılar ({0})", filteredArtists.length)}
        </h2>
      </div>

      {#if loadingArtists && filteredArtists.length === 0}
        <div class="spox-grid grid grid-cols-[repeat(auto-fill,minmax(124px,1fr))] gap-x-5 gap-y-6">
          {#each [1, 2, 3, 4, 5] as s (s)}
            <div class="aspect-square animate-pulse bg-white/[0.04] rounded-full"></div>
          {/each}
        </div>
      {:else if filteredArtists.length === 0}
        <div class="px-5 py-8 text-center text-xs text-muted">
          {normalizedQuery ? t("Aramanla eşleşen sanatçı bulunamadı.") : t("Takip edilen sanatçı bulunamadı.")}
        </div>
      {:else}
        <div class="spox-grid grid grid-cols-[repeat(auto-fill,minmax(124px,1fr))] gap-x-5 gap-y-6">
          {#each filteredArtists as artist (artist.id)}
            <button
              type="button"
              onclick={() =>
                tabsStore.openArtistTab({ id: artist.id, uri: artist.uri, name: artist.name })}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "artist", uri: artist.uri, name: artist.name })}
              class="spox-cover-card group flex min-w-0 flex-col items-center text-center"
            >
              <div class="aspect-square w-full max-w-36 overflow-hidden rounded-full bg-white/[0.05]">
                {#if artist.imageUrl}
                  <img
                    src={cachedCoverUrl(artist.imageUrl, 144)}
                    alt={artist.name}
                    loading="lazy"
                    decoding="async"
                    class="h-full w-full object-cover"
                  />
                {:else}
                  <div class="flex h-full w-full items-center justify-center text-faint">
                    <Icon name="music" size={20} />
                  </div>
                {/if}
              </div>
              <div dir="auto" class="mt-2.5 w-full truncate text-[12.5px] font-medium text-ink">
                {artist.name}
              </div>
              <span class="mt-0.5 text-[11px] text-muted">
                {t("Sanatçı")}
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </section>
  {/if}
</div>
