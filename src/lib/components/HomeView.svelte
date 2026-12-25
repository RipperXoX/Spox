<script module lang="ts">
  import type { AlbumSummary, ArtistSummary } from "../ipc/commands";

  let memHomeTopArtists: ArtistSummary[] = [];
  let memHomeArtistsLoadedAt = 0;
  let memNewReleases: AlbumSummary[] = [];
  let memNewReleasesLoadedAt = 0;
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import {
    cachedCoverUrl,
    getNewReleases,
    getTopArtistsMonth,
    type PlaylistSummary,
    type SystemHealth,
  } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    health: SystemHealth | null;
    onCreatePlaylist?: () => void;
  }

  let { health, onCreatePlaylist }: Props = $props();

  let topRowEl = $state<HTMLDivElement | null>(null);
  let mixesRowEl = $state<HTMLDivElement | null>(null);
  let recentRowEl = $state<HTMLDivElement | null>(null);

  const MIX_ACCENTS = [
    "#38d9e8",
    "#2ec26b",
    "#a78bfa",
    "#fb7185",
    "#fbbf24",
    "#60a5fa",
  ];
  let artistRowEl = $state<HTMLDivElement | null>(null);
  let releasesRowEl = $state<HTMLDivElement | null>(null);
  let newReleases = $state<AlbumSummary[]>(memNewReleases);
  let releasesLoaded = $state(memNewReleases.length > 0);
  let releasesLoading = $state(false);

  function formatAgo(ts: number): string {
    const diffMin = Math.max(0, Math.floor((Date.now() - ts) / 60000));
    if (diffMin < 1) return "Az önce";
    if (diffMin < 60) return `${diffMin} dk önce`;
    const diffHr = Math.floor(diffMin / 60);
    if (diffHr < 24) return `${diffHr} sa önce`;
    return `${Math.floor(diffHr / 24)} gün önce`;
  }
  let allRowEl = $state<HTMLDivElement | null>(null);

  let topArtists = $state<ArtistSummary[]>(memHomeTopArtists);
  let artistsLoading = $state(false);
  let artistsLoaded = $state(memHomeTopArtists.length > 0);

  function readPlayCounts(): Record<string, number> {
    if (typeof localStorage === "undefined") return {};
    try {
      const raw = localStorage.getItem("spox:playlist-plays:v1");
      return raw ? (JSON.parse(raw) as Record<string, number>) : {};
    } catch {
      return {};
    }
  }

  // Prioritize the user's most-played playlists (local frequency + Spotify Top Songs + active library).
  const mostPlayedPlaylists = $derived.by(() => {
    const counts = readPlayCounts();
    const list = [...spotifyStore.playlists];
    list.sort((a, b) => {
      const countDiff = (counts[b.id] ?? 0) - (counts[a.id] ?? 0);
      if (countDiff !== 0) return countDiff;
      const aTop = /top songs|en çok|favori|on repeat/i.test(a.name) ? 1 : 0;
      const bTop = /top songs|en çok|favori|on repeat/i.test(b.name) ? 1 : 0;
      if (aTop !== bTop) return bTop - aTop;
      return (b.trackCount ?? 0) - (a.trackCount ?? 0);
    });
    return list.slice(0, 12);
  });

  $effect(() => {
    const auth = spotifyStore.isAuthenticated;
    if (!auth) {
      untrack(() => {
        topArtists = [];
        artistsLoaded = false;
      });
      return;
    }

    untrack(() => {
      const fresh = memHomeArtistsLoadedAt > 0 && Date.now() - memHomeArtistsLoadedAt < 300_000;
      if ((artistsLoaded && fresh) || artistsLoading) return;
      artistsLoading = true;
      void getTopArtistsMonth(14)
        .then((res) => {
          topArtists = res;
          memHomeTopArtists = res;
          memHomeArtistsLoadedAt = Date.now();
          artistsLoaded = true;
        })
        .catch(() => {
          artistsLoaded = true;
        })
        .finally(() => {
          artistsLoading = false;
        });

      if (!appState.ecoMode) {
        const relFresh = memNewReleasesLoadedAt > 0 && Date.now() - memNewReleasesLoadedAt < 600_000;
        if (!(releasesLoaded && relFresh) && !releasesLoading) {
          releasesLoading = true;
          void getNewReleases(false)
            .then((res) => {
              newReleases = res;
              memNewReleases = res;
              memNewReleasesLoadedAt = Date.now();
              releasesLoaded = true;
            })
            .catch(() => {
              releasesLoaded = true;
            })
            .finally(() => {
              releasesLoading = false;
            });
        }
      }
    });
  });

  function scrollRow(el: HTMLDivElement | null, dir: -1 | 1) {
    if (!el) return;
    const step = Math.max(320, Math.round(el.clientWidth * 0.72));
    el.scrollBy({ left: dir * step, behavior: "smooth" });
  }

  function handleRowWheel(e: WheelEvent, el: HTMLDivElement | null) {
    if (!el) return;
    if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    if (e.shiftKey && e.deltaY !== 0) {
      e.preventDefault();
      el.scrollLeft += e.deltaY;
    }
  }

  function playPlaylistNow(e: MouseEvent, pl: PlaylistSummary) {
    e.stopPropagation();
    tabsStore.recordPlaylistVisit(pl.id);
    void spotifyStore.playContext(pl.uri, false);
  }
</script>

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <!-- Header -->
  <div class="mb-6 flex flex-wrap items-center justify-between gap-3">
    <div>
      <h1 class="text-xl font-medium tracking-tight text-[#eceef2]">
        Merhaba, {spotifyStore.user?.displayName ?? "Spox"}
      </h1>
      <p class="mt-0.5 text-xs text-[#7d828e]">
        {spotifyStore.localEngine?.running
          ? "Yerel ses motoru hazır"
          : (health?.audioEngine ?? "Spotify Connect hazır")}
        {#if spotifyStore.playback?.device}
          • {spotifyStore.playback.device.name}
        {/if}
      </p>
    </div>

    {#if appState.layout === "zen"}
      <div class="flex flex-wrap items-center gap-1.5">
        {#if onCreatePlaylist}
          <button
            type="button"
            onclick={onCreatePlaylist}
            class="inline-flex items-center gap-1.5 rounded-xl bg-[#38d9e8]/15 px-3 py-1.5 text-xs font-medium text-[#5eead4] ring-1 ring-inset ring-[#38d9e8]/30 transition-colors hover:bg-[#38d9e8]/25"
          >
            <Icon name="plus" size={13} />
            <span>Yeni Liste</span>
          </button>
        {/if}
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "liked", title: "Beğenilenler", kind: "liked" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="heart" size={13} />
          <span>Beğenilenler</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "downloads", title: "İndirilenler", kind: "downloads" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="download" size={13} />
          <span>İndirilenler</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "activity", title: "Etkinlik", kind: "activity" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="activity" size={13} />
          <span>Etkinlik</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "podcasts", title: "Podcastler", kind: "podcasts" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="podcast" size={13} />
          <span>Podcastler</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "library", title: "Kitaplığın", kind: "library" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="disc" size={13} />
          <span>Kitaplığın</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.toggleLyricsMain()}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="lyrics" size={13} />
          <span>Sözler</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "settings", title: "Ayarlar", kind: "settings" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="settings" size={13} />
          <span>Ayarlar</span>
        </button>
        <button
          type="button"
          onclick={() => appState.setLayout("classic")}
          class="rounded-xl bg-white/[0.09] px-3 py-1.5 text-xs font-medium text-[#eceef2] transition-colors hover:bg-white/[0.14]"
        >
          Zen'den Çık
        </button>
      </div>
    {/if}
  </div>

  <!-- 1. En Çok Dinlediğin Listeler (Horizontal Carousel) -->
  {#if mostPlayedPlaylists.length > 0}
    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">En Çok Dinlediğin Listeler</h2>
          <p class="text-[11px] text-[#787d89]">Sık dinlediğin ve öne çıkan çalma listelerin</p>
        </div>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={() => scrollRow(topRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sola kaydır"
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(topRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sağa kaydır"
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={topRowEl}
        onwheel={(e) => handleRowWheel(e, topRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-3.5 overflow-x-auto scroll-smooth pt-1 pl-px pr-6 pb-1"
      >
        {#each mostPlayedPlaylists as pl (pl.id)}
          <div
            role="button"
            tabindex="0"
            onclick={() => tabsStore.openPlaylistTab(pl)}
            onkeydown={(e) => e.key === "Enter" && tabsStore.openPlaylistTab(pl)}
            class="group flex w-40 shrink-0 cursor-pointer flex-col overflow-hidden rounded-2xl bg-white/[0.035] p-3 text-left ring-1 ring-white/[0.05] transition-all duration-150 hover:bg-white/[0.075] hover:ring-white/[0.11] sm:w-44"
          >
            <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl">
              <PlaylistCover
                imageUrl={pl.imageUrl}
                mosaicUrls={pl.mosaicUrls}
                alt={pl.name}
                sizeClass="h-full w-full"
                roundedClass="rounded-xl"
                iconSize={26}
              />
              <button
                type="button"
                onclick={(e) => playPlaylistNow(e, pl)}
                class="absolute right-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#111214] opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 hover:bg-[#5eead4]"
                title="Hemen Oynat"
                aria-label={`${pl.name} oynat`}
              >
                <Icon name="play" size={14} />
              </button>
            </div>
            <div class="w-full min-w-0 truncate text-[13px] font-medium text-[#eceef2]">{pl.name}</div>
            <div class="mt-0.5 flex w-full min-w-0 items-center justify-between gap-1.5 text-[11.5px] text-[#7d828e]">
              <span class="truncate">
                {pl.trackCount > 0 ? `${pl.trackCount} parça` : (pl.ownerName || "Çalma Listesi")}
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
    </section>
  {/if}

  <!-- 1.2. Senin İçin Mixler (Kişiselleştirilmiş Günlük Mixler) -->
  {#if topArtists.length > 0}
    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">Senin İçin Mixler</h2>
          <p class="text-[11px] text-[#787d89]">En çok dinlediğin sanatçılara göre hazırlanan anlık mixler</p>
        </div>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={() => scrollRow(mixesRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sola kaydır"
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(mixesRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sağa kaydır"
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={mixesRowEl}
        onwheel={(e) => handleRowWheel(e, mixesRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-3.5 overflow-x-auto scroll-smooth pt-1 pl-px pr-6 pb-1"
      >
        {#each topArtists.slice(0, 6) as artist, i (artist.id)}
          {@const accent = MIX_ACCENTS[i % MIX_ACCENTS.length]}
          <button
            type="button"
            onclick={() => void spotifyStore.startRadioForSeed(artist.uri, `${artist.name} Mix`)}
            class="group flex w-40 shrink-0 flex-col overflow-hidden rounded-2xl bg-white/[0.035] p-3 text-left ring-1 ring-white/[0.05] transition-all duration-150 hover:bg-white/[0.075] hover:ring-white/[0.11] sm:w-44"
          >
            <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl bg-[#111317]">
              {#if artist.imageUrl}
                <img
                  src={cachedCoverUrl(artist.imageUrl, 160)}
                  alt={artist.name}
                  loading="lazy"
                  decoding="async"
                  class="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.04]"
                />
              {:else}
                <div class="flex h-full w-full items-center justify-center text-[#6d727e]">
                  <Icon name="music" size={26} />
                </div>
              {/if}
              <div
                class="absolute inset-x-0 bottom-0 h-1.5"
                style="background-color: {accent};"
              ></div>
              <span
                class="absolute top-2 left-2 rounded-md bg-black/70 px-1.5 py-0.5 text-[10px] font-semibold tracking-wide text-white"
              >
                Mix {i + 1}
              </span>
              <span class="absolute right-2 bottom-3 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#111214] opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100">
                <Icon name="play" size={14} />
              </span>
            </div>
            <div class="w-full min-w-0 truncate text-[13px] font-medium text-[#eceef2]">
              {artist.name} Mix
            </div>
            <div class="mt-0.5 w-full min-w-0 truncate text-[11px] text-[#7d828e]">
              {artist.name} ve benzerleri
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- 1.5. Son Çalınanlar (Recently Played Tracks — Instant & Offline-ready) -->
  {#if spotifyStore.recentTracks.length > 0}
    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">Son Çalınanlar</h2>
          <p class="text-[11px] text-[#787d89]">En son dinlediğin parçalar</p>
        </div>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={() => scrollRow(recentRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sola kaydır"
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(recentRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sağa kaydır"
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={recentRowEl}
        onwheel={(e) => handleRowWheel(e, recentRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-3 overflow-x-auto scroll-smooth pt-1 pl-px pr-6 pb-1"
      >
        {#each spotifyStore.recentTracks.slice(0, 16) as entry (entry.track.id + ":" + entry.playedAt)}
          {@const isCur = spotifyStore.playback?.track?.uri === entry.track.uri}
          <button
            type="button"
            onclick={() => void spotifyStore.playTrack(entry.track, entry.contextUri ?? undefined)}
            class="group flex w-36 shrink-0 flex-col overflow-hidden rounded-2xl bg-white/[0.035] p-2.5 text-left ring-1 ring-white/[0.05] transition-all duration-150 hover:bg-white/[0.075] hover:ring-white/[0.11] sm:w-40"
          >
            <div class="relative mb-2 aspect-square w-full overflow-hidden rounded-xl bg-white/[0.05]">
              {#if entry.track.albumImageUrl}
                <img
                  src={cachedCoverUrl(entry.track.albumImageUrl, 160)}
                  alt={entry.track.albumName}
                  loading="lazy"
                  decoding="async"
                  class="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.03]"
                />
              {:else}
                <div class="flex h-full w-full items-center justify-center text-[#6d727e]">
                  <Icon name="music" size={22} />
                </div>
              {/if}
              <span class="absolute right-2 bottom-2 flex h-8 w-8 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#111214] opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100">
                <Icon name="play" size={13} />
              </span>
            </div>
            <div class="w-full truncate text-[12.5px] font-medium {isCur ? 'text-[#5eead4]' : 'text-[#eceef2]'}">
              {entry.track.name}
            </div>
            <div class="mt-0.5 flex w-full items-center justify-between gap-1 text-[11px] text-[#7d828e]">
              <span class="truncate">{entry.track.artists.join(", ")}</span>
              <span class="shrink-0 text-[10px] text-[#656a75]">{formatAgo(entry.playedAt)}</span>
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- 2. Bu Ayın En Çok Dinlenen Sanatçıları (Spotify-style Circular Horizontal Carousel) -->
  <section class="mb-7">
    <div class="mb-3 flex items-center justify-between gap-2">
      <div>
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
          Bu Ayın En Çok Dinlenen Sanatçıları
        </h2>
        <p class="text-[11px] text-[#787d89]">Son 4 haftada en çok dinlediğin sanatçılar</p>
      </div>
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          onclick={() => scrollRow(artistRowEl, -1)}
          class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
          aria-label="Sola kaydır"
        >
          <Icon name="chevron-left" size={14} />
        </button>
        <button
          type="button"
          onclick={() => scrollRow(artistRowEl, 1)}
          class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
          aria-label="Sağa kaydır"
        >
          <Icon name="chevron-right" size={14} />
        </button>
      </div>
    </div>

    {#if artistsLoading && topArtists.length === 0}
      <div class="flex gap-3.5 overflow-hidden">
        {#each [1, 2, 3, 4, 5, 6] as n (n)}
          <div class="flex w-36 shrink-0 flex-col items-center rounded-2xl bg-white/[0.035] p-3.5 ring-1 ring-white/[0.05] sm:w-40">
            <div class="mb-2.5 aspect-square w-full rounded-full bg-white/[0.05]"></div>
            <div class="h-3.5 w-2/3 rounded bg-white/[0.05]"></div>
          </div>
        {/each}
      </div>
    {:else if topArtists.length > 0}
      <div
        bind:this={artistRowEl}
        onwheel={(e) => handleRowWheel(e, artistRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-3.5 overflow-x-auto scroll-smooth pt-1 pl-px pr-6 pb-1"
      >
        {#each topArtists as artist (artist.id)}
          <button
            type="button"
            onclick={() =>
              tabsStore.openArtistTab({ id: artist.id, uri: artist.uri, name: artist.name })}
            class="group flex w-36 shrink-0 flex-col items-center overflow-hidden rounded-2xl bg-white/[0.035] p-3.5 text-center ring-1 ring-white/[0.05] transition-all duration-150 hover:bg-white/[0.075] hover:ring-white/[0.11] sm:w-40"
          >
            <div class="mb-2.5 aspect-square w-full overflow-hidden rounded-full bg-white/[0.05] shadow-md">
              {#if artist.imageUrl}
                <img
                  src={cachedCoverUrl(artist.imageUrl, 160)}
                  alt={artist.name}
                  loading="lazy"
                  decoding="async"
                  class="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.04]"
                />
              {:else}
                <div class="flex h-full w-full items-center justify-center text-[#6d727e]">
                  <Icon name="music" size={28} />
                </div>
              {/if}
            </div>
            <div class="w-full truncate text-[13px] font-medium text-[#eceef2]">{artist.name}</div>
            <div class="mt-0.5 text-[11px] text-[#7d828e]">Sanatçı</div>
          </button>
        {/each}
      </div>
    {:else}
      <div class="rounded-2xl bg-white/[0.025] px-4 py-6 text-center text-xs text-[#7d828e]">
        Birkaç parça dinledikçe bu ayın en çok dinlenen sanatçıları burada görünecek.
      </div>
    {/if}
  </section>

  <!-- 3. Tüm Çalma Listelerin (Horizontal Carousel so Zen Mode has full library access) -->
  {#if spotifyStore.playlists.length > 0}
    <section>
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
            Tüm Çalma Listelerin ({spotifyStore.playlists.length})
          </h2>
        </div>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={() => scrollRow(allRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sola kaydır"
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(allRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sağa kaydır"
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={allRowEl}
        onwheel={(e) => handleRowWheel(e, allRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-2.5 overflow-x-auto scroll-smooth pt-1 pl-px pr-6 pb-1"
      >
        {#each spotifyStore.playlists as pl (pl.id)}
          <button
            type="button"
            onclick={() => tabsStore.openPlaylistTab(pl)}
            class="flex w-56 shrink-0 items-center gap-3 overflow-hidden rounded-xl bg-white/[0.035] p-2.5 text-left ring-1 ring-white/[0.05] transition-all duration-150 hover:bg-white/[0.075] hover:ring-white/[0.11]"
          >
            <PlaylistCover
              imageUrl={pl.imageUrl}
              mosaicUrls={pl.mosaicUrls}
              alt={pl.name}
              sizeClass="h-11 w-11"
              iconSize={16}
            />
            <div class="min-w-0 flex-1">
              <div class="truncate text-[13px] font-medium text-[#eceef2]">{pl.name}</div>
              <div class="truncate text-[11.5px] text-[#7d828e]">{pl.trackCount} parça</div>
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Takip Ettiğin Sanatçılardan Yeni Çıkanlar -->
  {#if !appState.ecoMode && newReleases.length > 0}
    <section class="mt-7">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">Yeni Çıkanlar</h2>
          <p class="text-[11px] text-[#787d89]">Takip ettiğin sanatçılardan en güncel albüm ve tekliler</p>
        </div>
        <div class="flex items-center gap-1.5">
          <button
            type="button"
            onclick={() => scrollRow(releasesRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sola kaydır"
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(releasesRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.08] text-[#c5c9d2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.15] hover:text-white"
            aria-label="Sağa kaydır"
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={releasesRowEl}
        onwheel={(e) => handleRowWheel(e, releasesRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-3.5 overflow-x-auto scroll-smooth pt-1 pl-px pr-6 pb-1"
      >
        {#each newReleases as alb (alb.id)}
          <div
            role="button"
            tabindex="0"
            onclick={() => tabsStore.openAlbumTab({ id: alb.id, uri: alb.uri, name: alb.name })}
            onkeydown={(e) =>
              e.key === "Enter" && tabsStore.openAlbumTab({ id: alb.id, uri: alb.uri, name: alb.name })}
            class="group flex w-40 shrink-0 cursor-pointer flex-col overflow-hidden rounded-2xl bg-white/[0.035] p-3 text-left ring-1 ring-white/[0.05] transition-all duration-150 hover:bg-white/[0.075] hover:ring-white/[0.11] sm:w-44"
          >
            <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl bg-white/[0.05]">
              {#if alb.imageUrl}
                <img
                  src={cachedCoverUrl(alb.imageUrl, 160)}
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
                class="absolute right-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#111214] opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 hover:bg-[#5eead4]"
                title="Albümü Oynat"
                aria-label={`${alb.name} oynat`}
              >
                <Icon name="play" size={14} />
              </button>
            </div>
            <div class="w-full min-w-0 truncate text-[13px] font-medium text-[#eceef2]">{alb.name}</div>
            <div class="mt-0.5 w-full min-w-0 truncate text-[11.5px] text-[#7d828e]">
              {alb.artists.join(", ")}{alb.releaseDate ? ` • ${alb.releaseDate.slice(0, 4)}` : ""}
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}
</div>
