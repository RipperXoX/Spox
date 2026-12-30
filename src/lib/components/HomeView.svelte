<script module lang="ts">
  import { itemMenu } from "../itemMenu.svelte";
  import type { AlbumSummary, ArtistSummary, MixGroup } from "../ipc/commands";

  let memHomeTopArtists: ArtistSummary[] = [];
  let memHomeArtistsLoadedAt = 0;
  let memNewReleases: AlbumSummary[] = [];
  let memNewReleasesLoadedAt = 0;
  let memMixes: MixGroup[] = [];
  let memMixesLoadedAt = 0;
  let memMixKind: MixGroup["kind"] = "genre";
  let memSession = -1;
  let memBlendChanges = 0;
</script>

<script lang="ts">
  import { onward, t } from "../i18n";
  import { timeAgo } from "../format";
  import { untrack } from "svelte";
  import {
    cachedCoverUrl,
    getMixes,
    getNewReleases,
    getTopArtistsMonth,
    type PlaylistSummary,
    type SystemHealth,
  } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { blends } from "../stores/blends.svelte";
  import { downloadsStore } from "../stores/downloads.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import BlendCard from "./BlendCard.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import PlayingBars from "./PlayingBars.svelte";
  import Faces from "./Faces.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    health: SystemHealth | null;
    onCreatePlaylist?: () => void;
  }

  let { health, onCreatePlaylist }: Props = $props();

  // Another account may have signed in since this page was last open.
  if (memSession !== spotifyStore.sessionEpoch) {
    memSession = spotifyStore.sessionEpoch;
    memHomeTopArtists = [];
    memNewReleases = [];
    memMixes = [];
    memHomeArtistsLoadedAt = memNewReleasesLoadedAt = memMixesLoadedAt = 0;
  }

  if (memBlendChanges !== blends.changes) {
    memBlendChanges = blends.changes;
    memMixesLoadedAt = 0;
  }

  let topRowEl = $state<HTMLDivElement | null>(null);
  let mixesRowEl = $state<HTMLDivElement | null>(null);
  let recentRowEl = $state<HTMLDivElement | null>(null);

  const MIX_KINDS: Record<MixGroup["kind"], string> = {
    genre: t("Tür"),
    mood: t("Ruh Hali"),
    decade: t("Dönem"),
    artist: t("Sanatçı"),
    daily: t("Günlük"),
    discover: t("Keşif"),
    friends: t("Arkadaşlarla"),
    niche: t("Sıra Dışı"),
  };
  let mixGroups = $state.raw<MixGroup[]>(memMixes);
  let mixKind = $state(memMixKind);
  let mixesLoading = false;
  /// The page for friends is always there, since a first Blend is made on it. Spotify takes a while
  /// to put a new Blend there, so those of the library come first.
  const mixPages = $derived.by<MixGroup[]>(() => {
    if (mixGroups.length === 0) return mixGroups;
    const own = spotifyStore.playlists.filter((p) => blends.isBlend(p.id));
    const isNew = (mix: PlaylistSummary) => !own.some((p) => p.id === mix.id);
    const withOwn = (mixes: PlaylistSummary[]) => [...own, ...mixes.filter(isNew)];
    return mixGroups.some((group) => group.kind === "friends")
      ? mixGroups.map((group) => (group.kind === "friends" ? { ...group, mixes: withOwn(group.mixes) } : group))
      : [...mixGroups, { kind: "friends", mixes: own }];
  });
  const mixGroup = $derived(mixPages.find((group) => group.kind === mixKind) ?? mixPages[0]);
  const withFriends = $derived(mixGroup?.kind === "friends");

  function loadMixes() {
    mixesLoading = true;
    void getMixes()
      .then((groups) => {
        if (groups.length === 0) return;
        mixGroups = memMixes = groups;
        memMixesLoadedAt = Date.now();
      })
      .catch(() => {})
      .finally(() => {
        mixesLoading = false;
      });
  }

  function showMixes(kind: MixGroup["kind"]) {
    mixKind = memMixKind = kind;
    if (mixesRowEl) mixesRowEl.scrollLeft = 0;
  }

  let artistRowEl = $state<HTMLDivElement | null>(null);
  let releasesRowEl = $state<HTMLDivElement | null>(null);
  let newReleases = $state<AlbumSummary[]>(memNewReleases);
  let releasesLoaded = $state(memNewReleases.length > 0);
  let releasesLoading = $state(false);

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

  function loadTopArtists() {
    artistsLoading = true;
    void getTopArtistsMonth(14)
      .then((res) => {
        if (res.length === 0) return;
        topArtists = res;
        memHomeTopArtists = res;
        memHomeArtistsLoadedAt = Date.now();
        artistsLoaded = true;
      })
      .catch(() => {})
      .finally(() => {
        artistsLoading = false;
      });
  }

  const engineRunning = $derived(Boolean(spotifyStore.localEngine?.running));

  $effect(() => {
    const auth = spotifyStore.isAuthenticated;
    // Without the engine there is no answer, so both are asked for again once it runs.
    void engineRunning;
    if (!auth) return;

    untrack(() => {
      const fresh = memHomeArtistsLoadedAt > 0 && Date.now() - memHomeArtistsLoadedAt < 300_000;
      if (!(artistsLoaded && fresh) && !artistsLoading) loadTopArtists();
      if (Date.now() - memMixesLoadedAt > 3_600_000 && !mixesLoading) loadMixes();

      if (!appState.calm) {
        const relFresh = memNewReleasesLoadedAt > 0 && Date.now() - memNewReleasesLoadedAt < 600_000;
        if (!(releasesLoaded && relFresh) && !releasesLoading) {
          releasesLoading = true;
          void getNewReleases(false)
            .then((res) => {
              if (res.length === 0) return;
              newReleases = res;
              memNewReleases = res;
              memNewReleasesLoadedAt = Date.now();
              releasesLoaded = true;
            })
            .catch(() => {})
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
    el.scrollBy({ left: dir * onward * step, behavior: "smooth" });
  }

  function handleRowWheel(e: WheelEvent, el: HTMLDivElement | null) {
    if (!el) return;
    if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    if (e.shiftKey && e.deltaY !== 0) {
      e.preventDefault();
      el.scrollLeft += e.deltaY * onward;
    }
  }

  function playPlaylistNow(e: MouseEvent, pl: PlaylistSummary) {
    e.stopPropagation();
    tabsStore.recordPlaylistVisit(pl.id);
    void spotifyStore.playContext(pl.uri, false);
  }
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
  <div class="mt-2 mb-8 flex flex-wrap items-end justify-between gap-3">
    <div>
      <h1 class="text-3xl font-extrabold tracking-tight text-ink">
        {t("Merhaba, {0}", spotifyStore.user?.displayName ?? "Spox")}
      </h1>
      <p class="mt-0.5 text-xs text-muted">
        {spotifyStore.localEngine?.running
          ? t("Yerel ses motoru hazır")
          : (health?.audioEngine ?? t("Spotify Connect hazır"))}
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
            class="inline-flex items-center gap-1.5 rounded-xl bg-accent/15 px-3 py-1.5 text-xs font-medium text-accent-soft ring-1 ring-inset ring-accent/30 transition-colors hover:bg-accent/25"
          >
            <Icon name="plus" size={13} />
            <span>{t("Yeni Liste")}</span>
          </button>
        {/if}
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "liked", title: t("Beğenilenler"), kind: "liked" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="heart" size={13} />
          <span>{t("Beğenilenler")}</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "downloads", title: t("İndirilenler"), kind: "downloads" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="download" size={13} />
          <span>{t("İndirilenler")}</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "activity", title: t("Etkinlik"), kind: "activity" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="activity" size={13} />
          <span>{t("Etkinlik")}</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "podcasts", title: t("Podcastler"), kind: "podcasts" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="podcast" size={13} />
          <span>{t("Podcastler")}</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "library", title: t("Kitaplığın"), kind: "library" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="disc" size={13} />
          <span>{t("Kitaplığın")}</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.toggleLyricsMain()}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="lyrics" size={13} />
          <span>{t("Sözler")}</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "settings", title: t("Ayarlar"), kind: "settings" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="settings" size={13} />
          <span>{t("Ayarlar")}</span>
        </button>
        <button
          type="button"
          onclick={() => appState.setLayout("classic")}
          class="rounded-xl bg-white/[0.09] px-3 py-1.5 text-xs font-medium text-ink transition-colors hover:bg-white/[0.14]"
        >
          {t("Zen'den Çık")}
        </button>
      </div>
    {/if}
  </div>

  <!-- 1. En Çok Dinlediğin Listeler (Horizontal Carousel) -->
  {#if mostPlayedPlaylists.length > 0}
    <section class="mb-9">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[17px] font-bold tracking-tight text-ink">{t("En Çok Dinlediğin Listeler")}</h2>
          <p class="text-[11px] text-muted">{t("Sık dinlediğin ve öne çıkan çalma listelerin")}</p>
        </div>
        <div class="flex items-center gap-0.5">
          <button
            type="button"
            onclick={() => scrollRow(topRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sola kaydır")}
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(topRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sağa kaydır")}
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={topRowEl}
        onwheel={(e) => handleRowWheel(e, topRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-5 overflow-x-auto scroll-smooth me-[calc(-1*var(--page-x,0px))] pt-1 pl-px pe-8 pb-1"
      >
        {#each mostPlayedPlaylists as pl (pl.id)}
          <div
            role="button"
            tabindex="0"
            onclick={() => tabsStore.openPlaylistTab(pl)}
            oncontextmenu={(e) => itemMenu.show(e, { ...pl, kind: "playlist" })}
            onkeydown={(e) => e.key === "Enter" && tabsStore.openPlaylistTab(pl)}
            class="spox-cover-card group flex w-40 shrink-0 cursor-pointer flex-col text-start sm:w-44"
          >
            <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl">
              <PlaylistCover
                playlistId={pl.id} imageUrl={pl.imageUrl}
                mosaicUrls={pl.mosaicUrls}
                alt={pl.name}
                sizeClass="h-full w-full"
                roundedClass="rounded-xl"
                iconSize={26}
              />
              <button
                type="button"
                onclick={(e) => playPlaylistNow(e, pl)}
                class="absolute end-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-accent text-inverse opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 hover:bg-accent-soft"
                title={t("Hemen Oynat")}
                aria-label={t("{0} oynat", pl.name)}
              >
                <Icon name="play" size={14} />
              </button>
            </div>
            {@render playlistName(pl, "text-[13px]")}
            <div class="mt-0.5 flex w-full min-w-0 items-center justify-between gap-1.5 text-[11.5px] text-muted">
              <span dir="auto" class="truncate">
                {pl.trackCount > 0 ? t("{0} parça", pl.trackCount) : (pl.ownerName || t("Çalma Listesi"))}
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
    </section>
  {/if}

  <!-- Senin İçin Mixler -->
  {#if mixGroup || topArtists.length > 0}
    <section class="mb-9">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div class="min-w-0">
          <h2 class="text-[17px] font-bold tracking-tight text-ink">{t("Senin İçin Mixler")}</h2>
          <p class="text-[11px] text-muted">
            {withFriends
              ? t("Arkadaşlarınla ortak listelerin, her gün yenilenir")
              : mixGroup ? t("Spotify'ın dinlediklerine göre hazırladığı mixler") : t("En çok dinlediğin sanatçılardan radyolar")}
          </p>
        </div>
        <div class="flex items-center gap-0.5">
          <button
            type="button"
            onclick={() => scrollRow(mixesRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sola kaydır")}
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(mixesRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sağa kaydır")}
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      {#if mixPages.length > 1}
        <div class="mb-3.5 flex flex-wrap gap-1.5" role="tablist" aria-label={t("Mix türleri")}>
          {#each mixPages as group (group.kind)}
            {@const active = group === mixGroup}
            <button
              type="button"
              role="tab"
              aria-selected={active}
              onclick={() => showMixes(group.kind)}
              class="rounded-full px-3 py-1 text-[11.5px] font-medium transition-colors {active
                ? 'bg-ink text-inverse'
                : 'bg-white/[0.06] text-dim hover:bg-white/[0.1] hover:text-white'}"
            >
              {MIX_KINDS[group.kind]}
            </button>
          {/each}
        </div>
      {/if}

      <div
        bind:this={mixesRowEl}
        onwheel={(e) => handleRowWheel(e, mixesRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-5 overflow-x-auto scroll-smooth me-[calc(-1*var(--page-x,0px))] pt-1 pl-px pe-8 pb-1"
      >
        {#if withFriends}
          <button
            type="button"
            onclick={() => (appState.blendModal = true)}
            class="spox-cover-card group flex w-40 shrink-0 flex-col text-start sm:w-44"
          >
            <span
              class="spox-blend mb-2.5 flex aspect-square w-full items-center justify-center rounded-2xl"
            >
              <span class="flex transition-transform duration-300 ease-out group-hover:scale-105">
                <Faces
                  people={[{ name: spotifyStore.user?.displayName ?? "", imageUrl: spotifyStore.user?.avatarUrl ?? null }]}
                  size={82}
                />
                <span
                  class="z-10 -ms-5 flex h-[82px] w-[82px] items-center justify-center rounded-full border-2 border-dashed border-mid bg-white/[0.08] text-ink backdrop-blur-sm"
                >
                  <Icon name="plus" size={26} />
                </span>
              </span>
            </span>
            <span dir="auto" class="w-full truncate text-[13px] font-medium text-ink">{t("Blend Oluştur")}</span>
            <span dir="auto" class="mt-0.5 line-clamp-2 text-[11px] leading-snug text-muted">
              {t("Arkadaşınla zevkinizi tek listede birleştir")}
            </span>
          </button>
        {/if}
        {#each mixGroup?.mixes ?? [] as mix (mix.id)}
          {#if withFriends}
            <BlendCard playlist={mix} />
          {:else}
          <div
            role="button"
            tabindex="0"
            onclick={() => tabsStore.openPlaylistTab(mix)}
            oncontextmenu={(e) => itemMenu.show(e, { ...mix, kind: "playlist" })}
            onkeydown={(e) =>
              e.target === e.currentTarget && e.key === "Enter" && tabsStore.openPlaylistTab(mix)}
            class="spox-cover-card group flex w-40 shrink-0 cursor-pointer flex-col text-start sm:w-44"
          >
            <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl">
              <PlaylistCover
                playlistId={mix.id} imageUrl={mix.imageUrl}
                alt={mix.name}
                sizeClass="h-full w-full"
                roundedClass="rounded-xl"
                iconSize={26}
              />
              <button
                type="button"
                onclick={(e) => playPlaylistNow(e, mix)}
                class="absolute end-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-accent text-inverse opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 focus-visible:translate-y-0 focus-visible:opacity-100"
                title={t("Hemen Oynat")}
                aria-label={t("{0} oynat", mix.name)}
              >
                <Icon name="play" size={14} />
              </button>
            </div>
            {@render playlistName(mix, "text-[13px]")}
            <div dir="auto" class="mt-0.5 line-clamp-2 text-[11px] leading-snug text-muted">{mix.description}</div>
          </div>
          {/if}
        {:else}
          {#each mixGroup ? [] : topArtists.slice(0, 8) as artist (artist.id)}
            <button
              type="button"
              onclick={() => void spotifyStore.startRadioForSeed(artist.uri, artist.name)}
              class="spox-cover-card group flex w-40 shrink-0 flex-col text-start sm:w-44"
            >
              <PlaylistCover
                imageUrl={artist.imageUrl}
                alt={artist.name}
                sizeClass="aspect-square w-full"
                roundedClass="rounded-xl"
                iconSize={26}
              />
              <div dir="auto" class="mt-2.5 w-full min-w-0 truncate text-[13px] font-medium text-ink">
                {t("{0} Radyosu", artist.name)}
              </div>
              <div dir="auto" class="mt-0.5 w-full min-w-0 truncate text-[11px] text-muted">
                {t("{0} ve benzerleri", artist.name)}
              </div>
            </button>
          {/each}
        {/each}
      </div>
    </section>
  {/if}

  <!-- 1.5. Son Çalınanlar (Recently Played Tracks — Instant & Offline-ready) -->
  {#if spotifyStore.recentTracks.length > 0}
    <section class="mb-9">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[17px] font-bold tracking-tight text-ink">{t("Son Çalınanlar")}</h2>
          <p class="text-[11px] text-muted">{t("En son dinlediğin parçalar")}</p>
        </div>
        <div class="flex items-center gap-0.5">
          <button
            type="button"
            onclick={() => scrollRow(recentRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sola kaydır")}
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(recentRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sağa kaydır")}
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={recentRowEl}
        onwheel={(e) => handleRowWheel(e, recentRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-5 overflow-x-auto scroll-smooth me-[calc(-1*var(--page-x,0px))] pt-1 pl-px pe-8 pb-1"
      >
        {#each spotifyStore.recentTracks.slice(0, 16) as entry (entry.track.id + ":" + entry.playedAt)}
          {@const isCur = spotifyStore.playback?.track?.uri === entry.track.uri}
          <button
            type="button"
            onclick={() => void spotifyStore.playTrack(entry.track, entry.contextUri ?? undefined)}
            oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: entry.track }, {
              play: () => void spotifyStore.playTrack(entry.track, entry.contextUri ?? undefined),
            })}
            class="spox-cover-card group flex w-36 shrink-0 flex-col text-start sm:w-40"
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
                <div class="flex h-full w-full items-center justify-center text-faint">
                  <Icon name="music" size={22} />
                </div>
              {/if}
              <span class="absolute end-2 bottom-2 flex h-8 w-8 translate-y-1 items-center justify-center rounded-full bg-accent text-inverse opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100">
                <Icon name="play" size={13} />
              </span>
            </div>
            <div dir="auto" class="w-full truncate text-[12.5px] font-medium {isCur ? 'text-accent-soft' : 'text-ink'}">
              {entry.track.name}
            </div>
            <div class="mt-0.5 flex w-full items-center justify-between gap-1 text-[11px] text-muted">
              <span dir="auto" class="truncate">{entry.track.artists.join(", ")}</span>
              <span class="shrink-0 text-[10px] text-faint">{timeAgo(entry.playedAt)}</span>
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- 2. Bu Ayın En Çok Dinlenen Sanatçıları (Spotify-style Circular Horizontal Carousel) -->
  <section class="mb-9">
    <div class="mb-3 flex items-center justify-between gap-2">
      <div>
        <h2 class="text-[17px] font-bold tracking-tight text-ink">
          {t("Bu Ayın En Çok Dinlenen Sanatçıları")}
        </h2>
        <p class="text-[11px] text-muted">{t("Son 4 haftada en çok dinlediğin sanatçılar")}</p>
      </div>
      <div class="flex items-center gap-0.5">
        <button
          type="button"
          onclick={() => scrollRow(artistRowEl, -1)}
          class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
          aria-label={t("Sola kaydır")}
        >
          <Icon name="chevron-left" size={14} />
        </button>
        <button
          type="button"
          onclick={() => scrollRow(artistRowEl, 1)}
          class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
          aria-label={t("Sağa kaydır")}
        >
          <Icon name="chevron-right" size={14} />
        </button>
      </div>
    </div>

    {#if artistsLoading && topArtists.length === 0}
      <div class="flex gap-5 overflow-hidden">
        {#each [1, 2, 3, 4, 5, 6] as n (n)}
          <div class="flex w-36 shrink-0 flex-col items-center sm:w-40">
            <div class="mb-2.5 aspect-square w-full rounded-full bg-white/[0.05]"></div>
            <div class="h-3.5 w-2/3 rounded bg-white/[0.05]"></div>
          </div>
        {/each}
      </div>
    {:else if topArtists.length > 0}
      <div
        bind:this={artistRowEl}
        onwheel={(e) => handleRowWheel(e, artistRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-5 overflow-x-auto scroll-smooth me-[calc(-1*var(--page-x,0px))] pt-1 pl-px pe-8 pb-1"
      >
        {#each topArtists as artist (artist.id)}
          <button
            type="button"
            onclick={() =>
              tabsStore.openArtistTab({ id: artist.id, uri: artist.uri, name: artist.name })}
            oncontextmenu={(e) => itemMenu.show(e, { kind: "artist", uri: artist.uri, name: artist.name })}
            class="spox-cover-card group flex w-36 shrink-0 flex-col items-center text-center sm:w-40"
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
                <div class="flex h-full w-full items-center justify-center text-faint">
                  <Icon name="music" size={28} />
                </div>
              {/if}
            </div>
            <div dir="auto" class="w-full truncate text-[13px] font-medium text-ink">{artist.name}</div>
            <div class="mt-0.5 text-[11px] text-muted">{t("Sanatçı")}</div>
          </button>
        {/each}
      </div>
    {:else}
      <div class="py-6 text-xs text-muted">
        {t("Birkaç parça dinledikçe bu ayın en çok dinlenen sanatçıları burada görünecek.")}
      </div>
    {/if}
  </section>

  <!-- 3. Tüm Çalma Listelerin (Horizontal Carousel so Zen Mode has full library access) -->
  {#if spotifyStore.playlists.length > 0}
    <section>
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[17px] font-bold tracking-tight text-ink">
            {t("Tüm Çalma Listelerin ({0})", spotifyStore.playlists.length)}
          </h2>
        </div>
        <div class="flex items-center gap-0.5">
          <button
            type="button"
            onclick={() => scrollRow(allRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sola kaydır")}
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(allRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sağa kaydır")}
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={allRowEl}
        onwheel={(e) => handleRowWheel(e, allRowEl)}
        class="no-scrollbar spox-scroll-x-mask -ms-2 flex gap-1 overflow-x-auto scroll-smooth me-[calc(-1*var(--page-x,0px))] pe-8"
      >
        {#each spotifyStore.playlists as pl (pl.id)}
          <button
            type="button"
            onclick={() => tabsStore.openPlaylistTab(pl)}
            oncontextmenu={(e) => itemMenu.show(e, { ...pl, kind: "playlist" })}
            class="flex w-56 shrink-0 items-center gap-3 overflow-hidden rounded-xl p-2 text-start transition-colors hover:bg-white/[0.06]"
          >
            <PlaylistCover
              playlistId={pl.id} imageUrl={pl.imageUrl}
              mosaicUrls={pl.mosaicUrls}
              alt={pl.name}
              sizeClass="h-11 w-11"
              iconSize={16}
            />
            <div class="min-w-0 flex-1">
              {@render playlistName(pl, "text-[13px]")}
              <div dir="auto" class="truncate text-[11.5px] text-muted">{t("{0} parça", pl.trackCount)}</div>
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Takip Ettiğin Sanatçılardan Yeni Çıkanlar -->
  {#if !appState.ecoMode && newReleases.length > 0}
    <section class="mt-9">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[17px] font-bold tracking-tight text-ink">{t("Yeni Çıkanlar")}</h2>
          <p class="text-[11px] text-muted">{t("Takip ettiğin sanatçılardan en güncel albüm ve tekliler")}</p>
        </div>
        <div class="flex items-center gap-0.5">
          <button
            type="button"
            onclick={() => scrollRow(releasesRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sola kaydır")}
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(releasesRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Sağa kaydır")}
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={releasesRowEl}
        onwheel={(e) => handleRowWheel(e, releasesRowEl)}
        class="no-scrollbar spox-scroll-x-mask -mt-1 -ml-px flex gap-5 overflow-x-auto scroll-smooth me-[calc(-1*var(--page-x,0px))] pt-1 pl-px pe-8 pb-1"
      >
        {#each newReleases as alb (alb.id)}
          <div
            role="button"
            tabindex="0"
            onclick={() => tabsStore.openAlbumTab({ id: alb.id, uri: alb.uri, name: alb.name })}
            oncontextmenu={(e) => itemMenu.show(e, { kind: "album", uri: alb.uri, name: alb.name })}
            onkeydown={(e) =>
              e.key === "Enter" && tabsStore.openAlbumTab({ id: alb.id, uri: alb.uri, name: alb.name })}
            class="spox-cover-card group flex w-40 shrink-0 cursor-pointer flex-col text-start sm:w-44"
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
                class="absolute end-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-accent text-inverse opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 hover:bg-accent-soft"
                title={t("Albümü Oynat")}
                aria-label={t("{0} oynat", alb.name)}
              >
                <Icon name="play" size={14} />
              </button>
            </div>
            <div dir="auto" class="w-full min-w-0 truncate text-[13px] font-medium text-ink">{alb.name}</div>
            <div dir="auto" class="mt-0.5 w-full min-w-0 truncate text-[11.5px] text-muted">
              {alb.artists.join(", ")}{alb.releaseDate ? ` • ${alb.releaseDate.slice(0, 4)}` : ""}
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}
</div>
