<script lang="ts">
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
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    onCreatePlaylist: () => void;
  }

  let { onCreatePlaylist }: Props = $props();

  type FilterTab = "all" | "playlists" | "albums" | "downloads" | "local" | "recent" | "artists";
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

  const likedContextUri = $derived(
    spotifyStore.user?.id ? `spotify:user:${spotifyStore.user.id}:collection` : undefined
  );

  const normalizedQuery = $derived(searchQuery.trim().toLowerCase());

  const filteredPlaylists = $derived.by(() => {
    const q = normalizedQuery;
    const pinnedSet = new Set(appState.pinnedPlaylistIds);
    const list = q
      ? spotifyStore.playlists.filter(
          (p) =>
            p.name.toLowerCase().includes(q) ||
            p.ownerName.toLowerCase().includes(q) ||
            p.description.toLowerCase().includes(q)
        )
      : [...spotifyStore.playlists];
    list.sort((a, b) => {
      const aPin = pinnedSet.has(a.id) ? 1 : 0;
      const bPin = pinnedSet.has(b.id) ? 1 : 0;
      if (aPin !== bPin) return bPin - aPin;
      if (appState.playlistSort === "alpha") return a.name.localeCompare(b.name, "tr");
      if (appState.playlistSort === "tracks") return (b.trackCount ?? 0) - (a.trackCount ?? 0);
      return 0;
    });
    return list;
  });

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

  const downloadedPlaylistCards = $derived.by(() => {
    const dlSet = new Set((downloadsState?.items ?? []).map((i) => i.track.id));
    if (dlSet.size === 0) return [];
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
      const readyCount = snap.trackIds.filter((id) => dlSet.has(id)).length;
      if (readyCount > 0) {
        byId.set(snap.id, { ...snap, readyCount });
      }
    }

    for (const pl of spotifyStore.playlists) {
      if (byId.has(pl.id)) continue;
      const tracks = spotifyStore.playlistTracks[pl.id];
      if (!tracks) continue;
      const readyCount = tracks.filter((t) => dlSet.has(t.id)).length;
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

    const q = normalizedQuery;
    return Array.from(byId.values())
      .filter((p) => !q || p.name.toLowerCase().includes(q))
      .sort((a, b) => b.readyCount - a.readyCount || b.updatedAt - a.updatedAt);
  });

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
    spotifyStore.showToast("Yerel müzik klasörü eklendi");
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

  function formatAgo(ts: number): string {
    const diffMin = Math.max(0, Math.floor((Date.now() - ts) / 60000));
    if (diffMin < 1) return "Az önce";
    if (diffMin < 60) return `${diffMin} dk önce`;
    const diffHr = Math.floor(diffMin / 60);
    if (diffHr < 24) return `${diffHr} sa önce`;
    return `${Math.floor(diffHr / 24)} gün önce`;
  }

  function formatMb(bytes: number): string {
    if (bytes <= 0) return "0 MB";
    const mb = bytes / (1024 * 1024);
    return mb >= 1024 ? `${(mb / 1024).toFixed(2)} GB` : `${mb.toFixed(1)} MB`;
  }

  async function loadLibraryExtras() {
    void getDownloadsState()
      .then((st) => {
        downloadsState = st;
      })
      .catch(() => {});

    loadingArtists = true;
    void getFollowedArtists(30)
      .then((list) => {
        followedArtists = list;
      })
      .catch(() => {})
      .finally(() => {
        loadingArtists = false;
      });

    loadingAlbums = true;
    void getSavedAlbums(40, 0)
      .then((list) => {
        savedAlbums = list;
      })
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

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <!-- Header -->
  <div class="mb-5 flex flex-wrap items-center justify-between gap-3">
    <div>
      <h1 class="text-xl font-semibold tracking-tight text-[#eceef2]">Kitaplığın</h1>
      <p class="mt-0.5 text-xs text-[#7d828e]">
        Çalma listelerin, indirilenler kütüphanen, beğendiklerin ve takip ettiğin sanatçılar.
      </p>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <div class="flex w-56 items-center gap-2 rounded-xl bg-[#131418] px-3 py-1.5 ring-1 ring-white/[0.06] focus-within:ring-white/[0.16]">
        <Icon name="search" size={13} class="text-[#727783]" />
        <input
          type="text"
          bind:value={searchQuery}
          placeholder="Kitaplığında ara..."
          class="w-full bg-transparent text-xs text-[#eceef2] placeholder-[#656a75] outline-none"
        />
        {#if searchQuery}
          <button
            type="button"
            onclick={() => (searchQuery = "")}
            class="text-[#727783] hover:text-white"
            aria-label="Aramayı temizle"
          >
            <Icon name="close" size={11} />
          </button>
        {/if}
      </div>

      <button
        type="button"
        onclick={onCreatePlaylist}
        class="inline-flex items-center gap-1.5 rounded-xl bg-[#38d9e8]/15 px-3 py-1.5 text-xs font-medium text-[#5eead4] transition-colors hover:bg-[#38d9e8]/25"
      >
        <Icon name="plus" size={13} />
        <span>Yeni Liste</span>
      </button>
    </div>
  </div>

  <!-- Quick-Access Pinned Hubs (Beğenilenler, İndirilenler, Podcastler) -->
  {#if !normalizedQuery && activeFilter === "all"}
    <div class="mb-6 grid grid-cols-1 gap-2.5 lg:grid-cols-3">
      <div
        role="button"
        tabindex="0"
        onclick={() => tabsStore.openTab({ id: "liked", title: "Beğenilenler", kind: "liked" })}
        onkeydown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            tabsStore.openTab({ id: "liked", title: "Beğenilenler", kind: "liked" });
          }
        }}
        class="group flex cursor-pointer items-center gap-3 rounded-2xl bg-[#16181d] p-3 ring-1 ring-white/[0.06] transition-colors hover:bg-[#1c1f26]"
      >
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-[#38d9e8]/15 text-[#5eead4]">
          <Icon name="heart-filled" size={18} />
        </div>
        <div class="min-w-0 flex-1">
          <div class="truncate text-[13px] font-semibold text-[#eceef2]">Beğenilenler</div>
          <div class="truncate text-[11px] text-[#7d828e]">
            {spotifyStore.likedTracks.length > 0
              ? `${spotifyStore.likedTracks.length}${spotifyStore.likedHasMore ? "+" : ""} parça`
              : "Beğendiğin parçalar"}
          </div>
        </div>
        <button
          type="button"
          onclick={(e) => {
            e.stopPropagation();
            if (likedContextUri) void spotifyStore.playContext(likedContextUri, false);
          }}
          class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-[#38d9e8] text-[#0d1014] opacity-0 transition-opacity group-hover:opacity-100"
          title="Beğenilenleri çal"
          aria-label="Beğenilenleri çal"
        >
          <Icon name="play" size={13} />
        </button>
      </div>

      <div
        role="button"
        tabindex="0"
        onclick={() => tabsStore.openTab({ id: "downloads", title: "İndirilenler", kind: "downloads" })}
        onkeydown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            tabsStore.openTab({ id: "downloads", title: "İndirilenler", kind: "downloads" });
          }
        }}
        class="group flex cursor-pointer items-center gap-3 rounded-2xl bg-[#16181d] p-3 ring-1 ring-white/[0.06] transition-colors hover:bg-[#1c1f26]"
      >
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-300">
          <Icon name="download" size={18} />
        </div>
        <div class="min-w-0 flex-1">
          <div class="truncate text-[13px] font-semibold text-[#eceef2]">İndirilenler</div>
          <div class="truncate text-[11px] text-[#7d828e]">
            {downloadsState
              ? `${downloadsState.items.length} parça • ${formatMb(downloadsState.totalBytes)}`
              : "Çevrimdışı önbellek"}
          </div>
        </div>
        <Icon name="chevron-right" size={14} class="shrink-0 text-[#6d727e] group-hover:text-white" />
      </div>

      <div
        role="button"
        tabindex="0"
        onclick={() => tabsStore.openTab({ id: "podcasts", title: "Podcastler", kind: "podcasts" })}
        onkeydown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            tabsStore.openTab({ id: "podcasts", title: "Podcastler", kind: "podcasts" });
          }
        }}
        class="group flex cursor-pointer items-center gap-3 rounded-2xl bg-[#16181d] p-3 ring-1 ring-white/[0.06] transition-colors hover:bg-[#1c1f26]"
      >
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-violet-500/15 text-violet-300">
          <Icon name="podcast" size={18} />
        </div>
        <div class="min-w-0 flex-1">
          <div class="truncate text-[13px] font-semibold text-[#eceef2]">Podcastler</div>
          <div class="truncate text-[11px] text-[#7d828e]">Takip edilen yayınlar</div>
        </div>
        <Icon name="chevron-right" size={14} class="shrink-0 text-[#6d727e] group-hover:text-white" />
      </div>
    </div>
  {/if}

  <!-- Filter Pills -->
  <div class="mb-5 flex flex-wrap items-center gap-1.5">
    {#each [
      { id: "all", label: "Tümü" },
      { id: "playlists", label: `Çalma Listeleri (${spotifyStore.playlists.length})` },
      { id: "albums", label: `Albümler (${savedAlbums.length})` },
      { id: "downloads", label: `İndirilenler (${downloadsState?.items.length ?? 0})` },
      { id: "local", label: `Yerel Dosyalar (${localFiles.length})` },
      { id: "recent", label: `Son Çalınanlar (${spotifyStore.recentTracks.length})` },
      { id: "artists", label: `Sanatçılar (${followedArtists.length})` },
    ] as tab (tab.id)}
      {@const active = activeFilter === tab.id}
      <button
        type="button"
        onclick={() => (activeFilter = tab.id as FilterTab)}
        class="rounded-xl px-3 py-1.5 text-xs font-medium transition-colors {active
          ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/40'
          : 'bg-white/[0.04] text-[#989da8] hover:bg-white/[0.08] hover:text-white'}"
      >
        {tab.label}
      </button>
    {/each}
  </div>

  <!-- Playlists Section -->
  {#if activeFilter === "all" || activeFilter === "playlists"}
    <section class="mb-7">
      <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          Çalma Listeleri ({filteredPlaylists.length})
        </h2>
        <div class="flex gap-1 rounded-xl bg-[#111214] p-0.5 text-[11px]">
          {#each [
            { id: "default", label: "Varsayılan" },
            { id: "alpha", label: "A-Z" },
            { id: "tracks", label: "Parça" },
          ] as s (s.id)}
            <button
              type="button"
              onclick={() => appState.setPlaylistSort(s.id as "default" | "alpha" | "tracks")}
              class="rounded-lg px-2 py-0.5 font-medium transition-colors {appState.playlistSort === s.id
                ? 'bg-[#38d9e8]/18 text-[#5eead4]'
                : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
            >
              {s.label}
            </button>
          {/each}
        </div>
      </div>

      {#if filteredPlaylists.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-8 text-center text-xs text-[#787d89]">
          {normalizedQuery ? "Aramanla eşleşen çalma listesi bulunamadı." : "Henüz çalma listen yok."}
        </div>
      {:else}
        <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
          {#each filteredPlaylists as pl (pl.id)}
            <div
              role="button"
              tabindex="0"
              onclick={() => tabsStore.openPlaylistTab(pl)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  tabsStore.openPlaylistTab(pl);
                }
              }}
              class="group flex cursor-pointer flex-col rounded-2xl bg-[#16181d] p-3 text-left ring-1 ring-white/[0.05] transition-all hover:-translate-y-0.5 hover:bg-[#1c1f26]"
            >
              <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl">
                <PlaylistCover
                  imageUrl={pl.imageUrl}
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
                    void spotifyStore.playContext(pl.uri, false);
                  }}
                  class="absolute right-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#0d1014] opacity-0 shadow-lg transition-all duration-200 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105"
                  title="Listeyi çal"
                  aria-label="{pl.name} listesini çal"
                >
                  <Icon name="play" size={15} />
                </button>
              </div>
              <div class="truncate text-[12.5px] font-medium text-[#eceef2]">{pl.name}</div>
              <div class="mt-0.5 flex items-center justify-between gap-1.5 text-[11px] text-[#7d828e]">
                <span class="truncate">
                  {pl.trackCount > 0 ? `${pl.trackCount} parça` : pl.ownerName}
                </span>
                {#if spotifyStore.isPlaylistDownloaded(pl.id)}
                  <span
                    class="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-[#38d9e8]/14 px-1.5 py-0.5 text-[9.5px] font-medium text-[#5eead4]"
                    title="Çevrimdışı önbelleğe indirildi"
                  >
                    <Icon name="check" size={9} />
                    <span>İnik</span>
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
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          Kayıtlı Albümler ({filteredAlbums.length})
        </h2>
      </div>

      {#if loadingAlbums && filteredAlbums.length === 0}
        <div class="grid grid-cols-2 gap-3 sm:grid-cols-4 md:grid-cols-5">
          {#each [1, 2, 3, 4, 5] as s (s)}
            <div class="h-44 animate-pulse rounded-2xl bg-white/[0.03]"></div>
          {/each}
        </div>
      {:else if filteredAlbums.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-8 text-center text-xs text-[#787d89]">
          {normalizedQuery ? "Aramanla eşleşen albüm bulunamadı." : "Henüz kaydedilmiş albümün yok."}
        </div>
      {:else}
        <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
          {#each filteredAlbums as alb (alb.id)}
            <div
              role="button"
              tabindex="0"
              onclick={() => tabsStore.openAlbumTab({ id: alb.id, uri: alb.uri, name: alb.name })}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  tabsStore.openAlbumTab({ id: alb.id, uri: alb.uri, name: alb.name });
                }
              }}
              class="group flex cursor-pointer flex-col rounded-2xl bg-[#16181d] p-3 text-left ring-1 ring-white/[0.05] transition-all hover:-translate-y-0.5 hover:bg-[#1c1f26]"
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
                  <div class="flex h-full w-full items-center justify-center text-[#6d727e]">
                    <Icon name="disc" size={24} />
                  </div>
                {/if}
                <button
                  type="button"
                  onclick={(e) => {
                    e.stopPropagation();
                    void spotifyStore.playContext(alb.uri, false);
                  }}
                  class="absolute right-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#0d1014] opacity-0 shadow-lg transition-all duration-200 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105"
                  title="Albümü çal"
                  aria-label="{alb.name} albümünü çal"
                >
                  <Icon name="play" size={15} />
                </button>
              </div>
              <div class="truncate text-[12.5px] font-medium text-[#eceef2]">{alb.name}</div>
              <div class="mt-0.5 truncate text-[11px] text-[#7d828e]">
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
          <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
            İndirilen Çalma Listeleri ({downloadedPlaylistCards.length})
          </h2>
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
              class="group flex flex-col rounded-2xl bg-[#16181d] p-3 text-left ring-1 ring-white/[0.05] transition-all hover:-translate-y-0.5 hover:bg-[#1c1f26]"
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

    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between">
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          İndirilen Parçalar ({filteredDownloads.length})
        </h2>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "downloads", title: "İndirilenler", kind: "downloads" })}
          class="text-xs text-[#5eead4] hover:underline"
        >
          Önbellek Yönetimine Git →
        </button>
      </div>

      {#if filteredDownloads.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-10 text-center text-xs text-[#787d89]">
          Henüz indirilmiş parça yok. Herhangi bir liste veya şarkı satırındaki İndir butonuna tıklayarak çevrimdışı önbelleğe alabilirsin.
        </div>
      {:else}
        <div class="space-y-1 rounded-2xl bg-[#15171c] p-2 ring-1 ring-white/[0.06]">
          {#each filteredDownloads as item (item.track.id)}
            {@const active = spotifyStore.playback?.track?.uri === item.track.uri}
            <button
              type="button"
              onclick={() => void spotifyStore.playTrack(item.track)}
              class="spox-cv-row flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.05]"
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
                  <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                    <Icon name="music" size={14} />
                  </div>
                {/if}
              {/if}
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="truncate text-[13px] font-medium {active ? 'text-[#38d9e8]' : 'text-[#eceef2]'}">
                    {item.track.name}
                  </span>
                  {#if item.hasLyrics}
                    <span class="shrink-0 rounded bg-[#38d9e8]/12 px-1.5 py-0.5 text-[9.5px] font-medium text-[#5eead4]">
                      Sözler
                    </span>
                  {/if}
                </div>
                <div class="truncate text-[11.5px] text-[#7d828e]">
                  {item.track.artists.join(", ")} • {item.track.albumName}
                </div>
              </div>
              <span class="shrink-0 text-[11px] tabular-nums text-[#787d89]">
                {formatMb(item.fileSizeBytes)}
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
      <div class="rounded-2xl bg-[#15171c] p-3.5 ring-1 ring-white/[0.06]">
        <div class="mb-2 flex items-center justify-between gap-2">
          <div class="text-xs font-semibold text-[#eceef2]">Taranan Müzik Klasörleri (%100 Çevrimdışı)</div>
          <button
            type="button"
            disabled={loadingLocal}
            onclick={() => void refreshLocalFiles()}
            class="inline-flex items-center gap-1 rounded-lg bg-white/[0.06] px-2.5 py-1 text-[11px] text-[#c5c9d2] hover:bg-white/[0.1] hover:text-white disabled:opacity-50"
          >
            <Icon name="refresh" size={11} />
            <span>Tara</span>
          </button>
        </div>

        <div class="flex flex-wrap gap-1.5">
          {#each localFolders as folder (folder)}
            <span class="inline-flex items-center gap-1.5 rounded-lg bg-white/[0.05] px-2.5 py-1 text-[11px] text-[#b7bcc6]">
              <span class="max-w-72 truncate">{folder}</span>
              <button
                type="button"
                onclick={() => void removeLocalFolder(folder)}
                class="text-[#787d89] hover:text-red-300"
                title="Klasörü kaldır"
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
            placeholder="Klasör yolu ekle (örn. C:\Users\...\Music)"
            onkeydown={(e) => e.key === "Enter" && void addLocalFolder()}
            class="flex-1 rounded-xl bg-[#111214] px-3 py-1.5 text-xs text-[#eceef2] placeholder-[#656a75] outline-none ring-1 ring-white/[0.06] focus:ring-[#38d9e8]/45"
          />
          <button
            type="button"
            onclick={() => void addLocalFolder()}
            class="rounded-xl bg-[#38d9e8]/18 px-3 py-1.5 text-xs font-medium text-[#5eead4] hover:bg-[#38d9e8]/28"
          >
            Ekle
          </button>
        </div>
      </div>

      {#if activeLocalFile}
        <div class="rounded-2xl bg-[#16181d] p-3 ring-1 ring-[#38d9e8]/30">
          <div class="mb-2 flex items-center justify-between gap-2 text-xs">
            <div class="min-w-0">
              <span class="font-medium text-[#5eead4]">{activeLocalFile.title}</span>
              <span class="ml-1.5 text-[#7d828e]">• {activeLocalFile.artist}</span>
            </div>
            <span class="rounded bg-white/[0.06] px-1.5 py-0.5 text-[10px] text-[#989da8]">
              {activeLocalFile.ext}
            </span>
          </div>
          <audio bind:this={localAudioEl} controls class="h-8 w-full"></audio>
        </div>
      {/if}

      {#if filteredLocalFiles.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-10 text-center text-xs text-[#787d89]">
          {loadingLocal
            ? "Yerel müzik dosyaları taranıyor..."
            : "Bu klasörlerde MP3, FLAC, WAV, OGG veya M4A dosyası bulunamadı."}
        </div>
      {:else}
        <div class="space-y-1 rounded-2xl bg-[#15171c] p-2 ring-1 ring-white/[0.06]">
          {#each filteredLocalFiles as file (file.id)}
            {@const isPlayingLocal = activeLocalFile?.id === file.id}
            <button
              type="button"
              onclick={() => playLocalFile(file)}
              class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.05]"
            >
              <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] {isPlayingLocal ? 'text-[#5eead4]' : 'text-[#6d727e]'}">
                <Icon name="music" size={14} />
              </div>
              <div class="min-w-0 flex-1">
                <div class="truncate text-[13px] font-medium {isPlayingLocal ? 'text-[#5eead4]' : 'text-[#eceef2]'}">
                  {file.title}
                </div>
                <div class="truncate text-[11.5px] text-[#7d828e]">{file.artist}</div>
              </div>
              <span class="rounded bg-white/[0.05] px-1.5 py-0.5 text-[10px] text-[#8a8f9b]">
                {file.ext}
              </span>
              <span class="shrink-0 text-[11px] tabular-nums text-[#787d89]">
                {formatMb(file.sizeBytes)}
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
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          Son Çalınan Parçalar ({filteredRecent.length})
        </h2>
      </div>

      {#if filteredRecent.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-10 text-center text-xs text-[#787d89]">
          {normalizedQuery ? "Aramanla eşleşen son çalınan parça yok." : "Henüz çalınan parça kaydı yok."}
        </div>
      {:else}
        <div class="space-y-1 rounded-2xl bg-[#15171c] p-2 ring-1 ring-white/[0.06]">
          {#each filteredRecent as entry (entry.track.id + ":" + entry.playedAt)}
            {@const active = spotifyStore.playback?.track?.uri === entry.track.uri}
            <button
              type="button"
              onclick={() => void spotifyStore.playTrack(entry.track, entry.contextUri ?? undefined)}
              class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.05]"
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
                  <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                    <Icon name="music" size={14} />
                  </div>
                {/if}
              {/if}
              <div class="min-w-0 flex-1">
                <div class="truncate text-[13px] font-medium {active ? 'text-[#38d9e8]' : 'text-[#eceef2]'}">
                  {entry.track.name}
                </div>
                <div class="truncate text-[11.5px] text-[#7d828e]">
                  {entry.track.artists.join(", ")} • {entry.track.albumName}
                </div>
              </div>
              <span class="shrink-0 text-[11px] text-[#787d89]">
                {formatAgo(entry.playedAt)}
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
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          Takip Edilen Sanatçılar ({filteredArtists.length})
        </h2>
      </div>

      {#if loadingArtists && filteredArtists.length === 0}
        <div class="grid grid-cols-2 gap-3 sm:grid-cols-4 md:grid-cols-5">
          {#each [1, 2, 3, 4, 5] as s (s)}
            <div class="h-36 animate-pulse rounded-2xl bg-white/[0.03]"></div>
          {/each}
        </div>
      {:else if filteredArtists.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-8 text-center text-xs text-[#787d89]">
          {normalizedQuery ? "Aramanla eşleşen sanatçı bulunamadı." : "Takip edilen sanatçı bulunamadı."}
        </div>
      {:else}
        <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
          {#each filteredArtists as artist (artist.id)}
            <button
              type="button"
              onclick={() =>
                tabsStore.openArtistTab({ id: artist.id, uri: artist.uri, name: artist.name })}
              class="group flex flex-col items-center rounded-2xl bg-[#16181d] px-3 py-3.5 text-center ring-1 ring-white/[0.05] transition-all hover:-translate-y-0.5 hover:bg-[#1c1f26]"
            >
              <div class="h-16 w-16 overflow-hidden rounded-full bg-white/[0.05] ring-2 ring-white/[0.07] transition-transform duration-200 group-hover:scale-[1.05]">
                {#if artist.imageUrl}
                  <img
                    src={cachedCoverUrl(artist.imageUrl, 68)}
                    alt={artist.name}
                    loading="lazy"
                    decoding="async"
                    class="h-full w-full object-cover"
                  />
                {:else}
                  <div class="flex h-full w-full items-center justify-center text-[#6d727e]">
                    <Icon name="music" size={20} />
                  </div>
                {/if}
              </div>
              <div class="mt-2.5 w-full truncate text-[12.5px] font-medium text-[#eceef2]">
                {artist.name}
              </div>
              <span class="mt-1 rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10px] font-medium text-emerald-300">
                Sanatçı
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </section>
  {/if}
</div>
