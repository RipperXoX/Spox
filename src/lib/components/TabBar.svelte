<script lang="ts">
  import { t } from "../i18n";
  import { itemMenu } from "../itemMenu.svelte";
  import { songTime } from "../format";
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { tabsStore } from "../stores/tabs.svelte";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import {
    cachedCoverUrl,
    isTauriRuntime,
    searchProfiles,
    searchSpotify,
    type ArtistSummary,
    type PlaylistSummary,
    type ProfilePerson,
    type TrackItem,
    type UpdateInfo,
  } from "../ipc/commands";
  import { IS_MAC } from "../platform";
  import { withKeys } from "../shortcuts";
  import { isSearchForPerson } from "../peopleMatch";
  import { hasSpotifyLink } from "../spotifyLink";
  import Icon from "./Icon.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import NotificationsPopover from "./NotificationsPopover.svelte";

  type RecentSearchEntry = { kind: "track"; key: string; track: TrackItem };

  interface Props {
    update: UpdateInfo | null;
    onInstallUpdate: () => void;
  }

  let { update, onInstallUpdate }: Props = $props();

  const friendsOpen = $derived(
    tabsStore.splitTabId === "now-playing" && appState.rightPaneMode === "friends"
  );

  type QuickNavItem =
    | { kind: "profile"; key: string; profile: ProfilePerson }
    | { kind: "artist"; key: string; artist: ArtistSummary }
    | { kind: "playlist"; key: string; playlist: PlaylistSummary }
    | { kind: "track"; key: string; track: TrackItem };

  const RECENT_SEARCH_KEY = "spox:recent-searches:v1";
  const MAX_RECENT_SEARCHES = 20;

  function loadRecentSearches(): RecentSearchEntry[] {
    if (typeof localStorage === "undefined") return [];
    try {
      const raw = localStorage.getItem(RECENT_SEARCH_KEY);
      const parsed = raw ? (JSON.parse(raw) as Array<{ kind?: string; key?: string; track?: TrackItem }>) : [];
      if (!Array.isArray(parsed)) return [];
      const tracksOnly = parsed.filter(
        (item): item is RecentSearchEntry =>
          item?.kind === "track" && Boolean(item.key) && Boolean(item.track?.uri)
      );
      return tracksOnly.slice(0, MAX_RECENT_SEARCHES);
    } catch {
      return [];
    }
  }

  let isMaximized = $state(false);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let searchBoxEl = $state<HTMLDivElement | null>(null);

  let quickQuery = $state("");
  let quickArtists = $state<ArtistSummary[]>([]);
  let quickPlaylists = $state<PlaylistSummary[]>([]);
  let quickTracks = $state<TrackItem[]>([]);
  let quickProfiles = $state<ProfilePerson[]>([]);
  let quickLoading = $state(false);
  let quickPeopleLoading = $state(false);
  let dropdownOpen = $state(false);
  let activeIdx = $state(-1);
  let recentSearches = $state<RecentSearchEntry[]>(loadRecentSearches());

  const peopleFirst = $derived(
    isSearchForPerson(quickQuery, quickProfiles, {
      tracks: quickTracks,
      artists: quickArtists,
      albums: [],
      playlists: quickPlaylists,
    })
  );
  const quickPeopleItems = $derived(
    quickProfiles.map((profile) => ({ kind: "profile" as const, key: `u:${profile.uri}`, profile }))
  );
  /** Where the songs start in the list the arrow keys walk through. */
  const songsFrom = $derived(peopleFirst ? quickProfiles.length : 0);

  const quickNavItems = $derived<QuickNavItem[]>([
    ...(peopleFirst ? quickPeopleItems : []),
    ...quickTracks.map((track) => ({ kind: "track" as const, key: `t:${track.id}`, track })),
    ...quickPlaylists.map((playlist) => ({ kind: "playlist" as const, key: `p:${playlist.id}`, playlist })),
    ...quickArtists.map((artist) => ({ kind: "artist" as const, key: `a:${artist.id}`, artist })),
    ...(peopleFirst ? [] : quickPeopleItems),
  ]);

  const hasQuickResults = $derived(
    quickProfiles.length > 0 ||
      quickArtists.length > 0 ||
      quickPlaylists.length > 0 ||
      quickTracks.length > 0
  );

  function saveRecentSearches(next: RecentSearchEntry[]) {
    recentSearches = next.slice(0, MAX_RECENT_SEARCHES);
    if (typeof localStorage === "undefined") return;
    try {
      localStorage.setItem(RECENT_SEARCH_KEY, JSON.stringify(recentSearches));
    } catch {
      // ignore storage errors
    }
  }

  function addRecentTrack(track: TrackItem) {
    const key = `t:${track.uri}`;
    const filtered = recentSearches.filter((r) => r.key !== key);
    saveRecentSearches([{ kind: "track", key, track }, ...filtered]);
  }

  function removeRecentSearch(key: string) {
    saveRecentSearches(recentSearches.filter((r) => r.key !== key));
  }

  function clearRecentSearches() {
    saveRecentSearches([]);
  }

  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let peopleTimer: ReturnType<typeof setTimeout> | null = null;
  let requestSeq = 0;

  function clearTimers() {
    if (searchTimer) clearTimeout(searchTimer);
    if (peopleTimer) clearTimeout(peopleTimer);
    quickPeopleLoading = false;
  }

  onMount(() => {
    const onOutsidePointerDown = (e: PointerEvent) => {
      if (dropdownOpen && !itemMenu.open && searchBoxEl && !searchBoxEl.contains(e.target as Node)) {
        dropdownOpen = false;
        activeIdx = -1;
        searchInputEl?.blur();
      }
    };

    window.addEventListener("pointerdown", onOutsidePointerDown, true);

    if (!isTauriRuntime()) {
      return () => {
        window.removeEventListener("pointerdown", onOutsidePointerDown, true);
      };
    }

    let disposed = false;
    const win = getCurrentWindow();
    void win.isMaximized().then((m) => {
      if (!disposed) isMaximized = m;
    });
    let unlisten: (() => void) | null = null;
    void win
      .onResized(() => {
        void win.isMaximized().then((m) => {
          if (!disposed) isMaximized = m;
        });
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      });

    return () => {
      disposed = true;
      clearTimers();
      window.removeEventListener("pointerdown", onOutsidePointerDown, true);
      unlisten?.();
    };
  });

  $effect(() => {
    if (!spotifyStore.isAuthenticated) {
      clearTimers();
      requestSeq += 1;
      quickQuery = "";
      quickArtists = [];
      quickPlaylists = [];
      quickTracks = [];
      quickProfiles = [];
      quickLoading = false;
      dropdownOpen = false;
      activeIdx = -1;
    }
  });

  function handleQuickInput(val: string) {
    quickQuery = val;
    activeIdx = -1;
    clearTimers();
    const seq = ++requestSeq;

    const trimmed = val.trim();
    if (!trimmed) {
      quickArtists = [];
      quickPlaylists = [];
      quickTracks = [];
      quickProfiles = [];
      quickLoading = false;
      dropdownOpen = recentSearches.length > 0;
      return;
    }

    dropdownOpen = true;
    if (trimmed.length < 2) {
      quickArtists = [];
      quickPlaylists = [];
      quickTracks = [];
      quickProfiles = [];
      quickLoading = false;
      return;
    }

    if (hasSpotifyLink(trimmed)) {
      clearAndCloseSearch();
      // The field never re-rendered with the link in it, so it has to be emptied by hand.
      if (searchInputEl) searchInputEl.value = "";
      appState.linkModal = { link: trimmed };
      return;
    }

    quickProfiles = [];
    quickLoading = true;
    quickPeopleLoading = true;
    searchTimer = setTimeout(() => {
      void searchSpotify(trimmed, 10)
        .then((res) => {
          if (seq !== requestSeq) return;
          quickArtists = res.artists.slice(0, 4);
          quickPlaylists = res.playlists.slice(0, 4);
          quickTracks = res.tracks.slice(0, 5);
        })
        .catch(() => {
          if (seq !== requestSeq) return;
          quickArtists = [];
          quickPlaylists = [];
          quickTracks = [];
        })
        .finally(() => {
          if (seq === requestSeq) quickLoading = false;
        });
    }, 220);
    // People are a second request, so they come after the songs.
    peopleTimer = setTimeout(() => {
      void searchProfiles(trimmed)
        .then((people) => {
          if (seq !== requestSeq) return;
          // People may go above the rest, so the chosen row can move.
          const chosen = quickNavItems[activeIdx]?.key;
          quickProfiles = people.slice(0, 3);
          activeIdx = chosen ? quickNavItems.findIndex((item) => item.key === chosen) : -1;
        })
        .catch(() => {})
        .finally(() => {
          if (seq === requestSeq) quickPeopleLoading = false;
        });
    }, 600);
  }

  function openFullSearch() {
    clearTimers();
    requestSeq += 1;
    quickLoading = false;
    const trimmed = quickQuery.trim();
    dropdownOpen = false;
    activeIdx = -1;
    searchInputEl?.blur();
    tabsStore.openTab({ id: "search", title: t("Keşfet & Ara"), kind: "search" });
    if (trimmed) {
      void spotifyStore.search(trimmed);
      void spotifyStore.searchPeople(trimmed);
    }
  }

  function clearAndCloseSearch() {
    clearTimers();
    requestSeq += 1;
    quickQuery = "";
    quickArtists = [];
    quickPlaylists = [];
    quickTracks = [];
    quickProfiles = [];
    quickLoading = false;
    dropdownOpen = false;
    activeIdx = -1;
    searchInputEl?.blur();
  }

  function closeDropdown() {
    dropdownOpen = false;
    activeIdx = -1;
    searchInputEl?.blur();
  }

  async function playQuickTrack(track: TrackItem) {
    dropdownOpen = false;
    activeIdx = -1;
    searchInputEl?.blur();
    addRecentTrack(track);
    await spotifyStore.playTrack(track);
  }

  function openQuickArtist(artist: ArtistSummary) {
    dropdownOpen = false;
    activeIdx = -1;
    searchInputEl?.blur();
    tabsStore.openArtistTab(artist);
  }

  function openQuickPlaylist(playlist: PlaylistSummary) {
    dropdownOpen = false;
    activeIdx = -1;
    searchInputEl?.blur();
    tabsStore.openPlaylistTab(playlist);
  }

  function openQuickProfile(profile: ProfilePerson) {
    dropdownOpen = false;
    activeIdx = -1;
    searchInputEl?.blur();
    tabsStore.openUserProfileTab({ id: profile.uri, name: profile.name });
  }

  function handleSearchKeyDown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      dropdownOpen = false;
      activeIdx = -1;
      searchInputEl?.blur();
    } else if (e.key === "ArrowDown" && dropdownOpen && quickNavItems.length > 0) {
      e.preventDefault();
      activeIdx = (activeIdx + 1) % quickNavItems.length;
    } else if (e.key === "ArrowUp" && dropdownOpen && quickNavItems.length > 0) {
      e.preventDefault();
      activeIdx = activeIdx <= 0 ? quickNavItems.length - 1 : activeIdx - 1;
    } else if (e.key === "Enter") {
      e.preventDefault();
      const selected = dropdownOpen && activeIdx >= 0 ? quickNavItems[activeIdx] : null;
      if (selected?.kind === "profile") {
        openQuickProfile(selected.profile);
      } else if (selected?.kind === "artist") {
        openQuickArtist(selected.artist);
      } else if (selected?.kind === "playlist") {
        openQuickPlaylist(selected.playlist);
      } else if (selected?.kind === "track") {
        void playQuickTrack(selected.track);
      } else {
        openFullSearch();
      }
    }
  }

  async function minimizeWin() {
    if (isTauriRuntime()) await getCurrentWindow().minimize();
  }

  async function toggleMaximizeWin() {
    // On macOS, Tauri's drag region already answers the double-click. Two toggles would cancel out.
    if (isTauriRuntime() && !IS_MAC) {
      const win = getCurrentWindow();
      await win.toggleMaximize();
      isMaximized = await win.isMaximized();
    }
  }

  async function closeWin() {
    if (isTauriRuntime()) await getCurrentWindow().close();
  }
</script>

{#snippet quickPeople()}
  <div class="px-2 pt-2.5 pb-1 text-[10.5px] font-medium text-faint">
    {t("Profiller")}
  </div>
  {#each quickProfiles as person, uIdx (person.uri)}
    {@const navIdx =
      (peopleFirst ? 0 : quickTracks.length + quickPlaylists.length + quickArtists.length) + uIdx}
    <button
      type="button"
      onmouseenter={() => (activeIdx = navIdx)}
      onclick={() => openQuickProfile(person)}
      oncontextmenu={(e) => itemMenu.show(e, { kind: "user", uri: person.uri, name: person.name }, { onLeave: closeDropdown })}
      class="group flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-start transition-colors {activeIdx === navIdx
        ? 'bg-white/[0.08]'
        : 'hover:bg-white/[0.06]'}"
    >
      {#if person.imageUrl}
        <img
          src={cachedCoverUrl(person.imageUrl, 36)}
          alt={person.name}
          class="h-9 w-9 shrink-0 rounded-full object-cover"
        />
      {:else}
        <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-white/[0.07] text-xs font-semibold text-accent-soft">
          {person.name.slice(0, 1).toUpperCase()}
        </div>
      {/if}
      <div class="min-w-0 flex-1">
        <div dir="auto" class="truncate text-[13px] font-medium text-ink">{person.name}</div>
        <div dir="auto" class="truncate text-[11.5px] text-mid">{t("Profil")}</div>
      </div>
    </button>
  {/each}
{/snippet}

{#snippet queueButton(track: TrackItem)}
  <button
    type="button"
    onclick={() => void spotifyStore.enqueueTracks([track])}
    class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-muted transition-colors hover:bg-white/[0.1] hover:text-accent-soft"
    title={t("Sıraya ekle")}
    aria-label={t("{0} şarkısını sıraya ekle", track.name)}
  >
    <Icon name="queue" size={14} />
  </button>
{/snippet}

<!-- On macOS the system draws its own window buttons over the left end of this bar. -->
<header
  class="spox-clear relative z-30 flex h-12 shrink-0 items-center bg-page {IS_MAC ? 'ps-[84px]' : 'ps-3'}"
>
  <!-- Left: Brand + Back/Forward history -->
  <div class="flex shrink-0 items-center gap-2">
    <button
      type="button"
      onclick={() => tabsStore.openTab({ id: "home", title: t("Ana Sayfa"), kind: "home" })}
      class="flex h-8 items-center gap-2 rounded-lg px-1.5 text-[13px] font-medium tracking-tight text-soft transition-colors hover:bg-white/[0.05]"
      title={t("Ana Sayfa")}
    >
      <img
        src="/spox-icon.png"
        alt="Spox"
        class="pointer-events-none h-6 w-6 rounded-lg object-cover"
      />
      <span class="pointer-events-none">Spox</span>
    </button>

    {#if spotifyStore.isAuthenticated}
      <div class="flex items-center gap-0.5">
        <button
          type="button"
          onclick={() => tabsStore.goBack()}
          disabled={!tabsStore.canGoBack}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-mid transition-colors hover:bg-white/[0.06] hover:text-ink disabled:opacity-30 disabled:hover:bg-transparent"
          title={withKeys(t("Geri"), "back")}
          aria-label={t("Geri")}
        >
          <Icon name="chevron-left" size={15} />
        </button>
        <button
          type="button"
          onclick={() => tabsStore.goForward()}
          disabled={!tabsStore.canGoForward}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-mid transition-colors hover:bg-white/[0.06] hover:text-ink disabled:opacity-30 disabled:hover:bg-transparent"
          title={withKeys(t("İleri"), "forward")}
          aria-label={t("İleri")}
        >
          <Icon name="chevron-right" size={15} />
        </button>
      </div>
    {/if}
  </div>

  <!-- Left draggable spacer -->
  <div
    data-tauri-drag-region
    ondblclick={toggleMaximizeWin}
    role="presentation"
    class="h-full min-w-4 flex-1"
  ></div>

  <!-- Center: Prominent Search Bar with Floating Quick-Results Dropdown -->
  {#if spotifyStore.isAuthenticated}
    <div bind:this={searchBoxEl} data-tour="search" class="relative mx-2 w-full max-w-[460px] min-w-[220px]">
      <div
        class="flex h-9 w-full items-center gap-2.5 rounded-xl bg-raised px-3.5 ring-1 ring-white/[0.07] transition-colors focus-within:bg-raised focus-within:ring-white/[0.18]"
      >
        <Icon name="search" size={15} class="shrink-0 text-muted" />
        <input
          bind:this={searchInputEl}
          id="spox-search"
          type="text"
          value={quickQuery}
          oninput={(e) => handleQuickInput((e.currentTarget as HTMLInputElement).value)}
          onfocus={() => {
            if (quickQuery.trim().length >= 2 || recentSearches.length > 0) {
              dropdownOpen = true;
            }
          }}
          onkeydown={handleSearchKeyDown}
          placeholder={withKeys(t("Ne dinlemek istiyorsun?"), "search")}
          class="w-full bg-transparent text-[13px] text-ink placeholder-faint outline-none"
        />
        {#if quickQuery}
          <button
            type="button"
            onclick={clearAndCloseSearch}
            class="flex h-5 w-5 shrink-0 items-center justify-center rounded-md text-muted hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Aramayı temizle")}
          >
            <Icon name="close" size={12} />
          </button>
        {/if}
      </div>

      {#if dropdownOpen && quickQuery.trim().length === 0 && recentSearches.length > 0}
        <div
          class="spox-pop-enter absolute start-0 end-0 top-[calc(100%+6px)] z-50 overflow-hidden rounded-2xl bg-raised shadow-[0_20px_56px_rgba(0,0,0,0.65)] ring-1 ring-white/[0.09]"
        >
          <div class="flex items-center justify-between px-3.5 pt-2.5 pb-1">
            <span class="text-[10.5px] font-medium text-faint">{t("Son Aramalar")}</span>
            <button
              type="button"
              onclick={clearRecentSearches}
              class="text-[11px] text-muted transition-colors hover:text-ink"
            >
              {t("Temizle")}
            </button>
          </div>

          <div class="no-scrollbar max-h-[min(520px,70vh)] overflow-x-hidden overflow-y-auto px-1.5 pb-1.5">
            {#each recentSearches as item (item.key)}
              <div
                role="presentation"
                oncontextmenu={(e) =>
                  itemMenu.show(e, { kind: "track", track: item.track }, {
                    play: () => void playQuickTrack(item.track),
                    onLeave: closeDropdown,
                    remove: { label: t("Geçmişten Kaldır"), run: () => removeRecentSearch(item.key) },
                  })}
                class="group flex items-center gap-1 rounded-xl px-1 transition-colors hover:bg-white/[0.06]"
              >
                <button
                  type="button"
                  onclick={() => void playQuickTrack(item.track)}
                  class="flex min-w-0 flex-1 items-center gap-3 px-1.5 py-2 text-start"
                >
                  <div class="relative h-9 w-9 shrink-0 overflow-hidden rounded-lg bg-white/[0.05]">
                    {#if item.track.albumImageUrl}
                      <img
                        src={cachedCoverUrl(item.track.albumImageUrl, 36)}
                        alt={item.track.albumName}
                        class="h-full w-full object-cover"
                      />
                    {:else}
                      <div class="flex h-full w-full items-center justify-center text-faint">
                        <Icon name="music" size={14} />
                      </div>
                    {/if}
                  </div>
                  <div class="min-w-0 flex-1">
                    <div dir="auto" class="truncate text-[13px] font-medium text-ink">{item.track.name}</div>
                    <div dir="auto" class="truncate text-[11px] text-mid">
                      {t("Şarkı • {0}", item.track.artists.join(", "))}
                    </div>
                  </div>
                </button>

                {@render queueButton(item.track)}
                <button
                  type="button"
                  onclick={() => removeRecentSearch(item.key)}
                  class="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-faint opacity-0 transition-opacity group-hover:opacity-100 hover:bg-white/[0.08] hover:text-white"
                  title={t("Geçmişten kaldır")}
                  aria-label={t("Geçmişten kaldır")}
                >
                  <Icon name="close" size={11} />
                </button>
              </div>
            {/each}
          </div>
        </div>
      {:else if dropdownOpen && quickQuery.trim().length > 0}
        <div
          class="spox-pop-enter absolute start-0 end-0 top-[calc(100%+6px)] z-50 overflow-hidden rounded-2xl bg-raised shadow-[0_20px_56px_rgba(0,0,0,0.65)] ring-1 ring-white/[0.09]"
        >
          {#if (quickLoading || quickPeopleLoading) && !hasQuickResults}
            <div class="px-4 py-5 text-center text-xs text-muted">{t("Aranıyor...")}</div>
          {:else if !hasQuickResults && quickQuery.trim().length >= 2}
            <div class="px-4 py-5 text-center text-xs text-muted">
              {t("Hızlı eşleşme bulunamadı.")}
            </div>
          {:else if hasQuickResults}
            <div class="no-scrollbar max-h-[min(520px,70vh)] overflow-x-hidden overflow-y-auto px-1.5 pb-1.5">
              {#if peopleFirst}
                {@render quickPeople()}
              {/if}
              {#if quickTracks.length > 0}
                <div class="px-2 pt-2.5 pb-1 text-[10.5px] font-medium text-faint">
                  {t("Şarkılar")}
                </div>
                {#each quickTracks as track, idx (track.id)}
                  {@const navIdx = songsFrom + idx}
                  <div
                    role="presentation"
                    onmouseenter={() => (activeIdx = navIdx)}
                    oncontextmenu={(e) =>
                      itemMenu.show(e, { kind: "track", track }, {
                        play: () => void playQuickTrack(track),
                        onLeave: closeDropdown,
                      })}
                    class="group flex items-center rounded-xl pe-2 transition-colors {activeIdx === navIdx
                      ? 'bg-white/[0.08]'
                      : 'hover:bg-white/[0.06]'}"
                  >
                  <button
                    type="button"
                    onclick={() => void playQuickTrack(track)}
                    class="flex min-w-0 flex-1 items-center gap-3 py-2 pe-2 ps-2.5 text-start"
                  >
                    <div class="relative h-9 w-9 shrink-0 overflow-hidden rounded-lg bg-white/[0.05]">
                      {#if track.albumImageUrl}
                        <img
                          src={cachedCoverUrl(track.albumImageUrl, 36)}
                          alt={track.albumName}
                          class="h-full w-full object-cover"
                        />
                      {:else}
                        <div class="flex h-full w-full items-center justify-center text-faint">
                          <Icon name="music" size={14} />
                        </div>
                      {/if}
                      <div
                        class="absolute inset-0 flex items-center justify-center bg-black/50 opacity-0 transition-opacity group-hover:opacity-100"
                      >
                        <Icon name="play" size={13} class="text-white" />
                      </div>
                    </div>

                    <div class="min-w-0 flex-1">
                      <div dir="auto" class="truncate text-[13px] font-medium text-ink">{track.name}</div>
                      <div dir="auto" class="truncate text-[11.5px] text-mid">
                        {track.artists.join(", ")}
                      </div>
                    </div>

                    <span class="shrink-0 text-[11px] tabular-nums text-faint">
                      {songTime(track.durationMs)}
                    </span>
                  </button>
                  {@render queueButton(track)}
                  </div>
                {/each}
              {/if}

              {#if quickPlaylists.length > 0}
                <div class="px-2 pt-2.5 pb-1 text-[10.5px] font-medium text-faint">
                  {t("Çalma Listeleri")}
                </div>
                {#each quickPlaylists as pl, pIdx (pl.id)}
                  {@const navIdx = songsFrom + quickTracks.length + pIdx}
                  <button
                    type="button"
                    onmouseenter={() => (activeIdx = navIdx)}
                    onclick={() => openQuickPlaylist(pl)}
                    oncontextmenu={(e) => itemMenu.show(e, { ...pl, kind: "playlist" }, { onLeave: closeDropdown })}
                    class="group flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-start transition-colors {activeIdx === navIdx
                      ? 'bg-white/[0.08]'
                      : 'hover:bg-white/[0.06]'}"
                  >
                    <PlaylistCover
                      playlistId={pl.id} imageUrl={pl.imageUrl}
                      mosaicUrls={pl.mosaicUrls}
                      alt={pl.name}
                      sizeClass="h-9 w-9"
                      roundedClass="rounded-lg"
                      iconSize={14}
                    />
                    <div class="min-w-0 flex-1">
                      <div dir="auto" class="truncate text-[13px] font-medium text-ink">{pl.name}</div>
                      <div dir="auto" class="truncate text-[11.5px] text-mid">
                        {t("Çalma Listesi • {0}", pl.ownerName)}
                      </div>
                    </div>
                  </button>
                {/each}
              {/if}

              {#if quickArtists.length > 0}
                <div class="px-2 pt-2.5 pb-1 text-[10.5px] font-medium text-faint">
                  {t("Sanatçılar")}
                </div>
                {#each quickArtists as artist, aIdx (artist.id)}
                  {@const navIdx = songsFrom + quickTracks.length + quickPlaylists.length + aIdx}
                  <button
                    type="button"
                    onmouseenter={() => (activeIdx = navIdx)}
                    onclick={() => openQuickArtist(artist)}
                    oncontextmenu={(e) => itemMenu.show(e, { kind: "artist", uri: artist.uri, name: artist.name }, { onLeave: closeDropdown })}
                    class="group flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-start transition-colors {activeIdx === navIdx
                      ? 'bg-white/[0.08]'
                      : 'hover:bg-white/[0.06]'}"
                  >
                    {#if artist.imageUrl}
                      <img
                        src={cachedCoverUrl(artist.imageUrl, 36)}
                        alt={artist.name}
                        class="h-9 w-9 shrink-0 rounded-full object-cover"
                      />
                    {:else}
                      <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-white/[0.07] text-faint">
                        <Icon name="music" size={14} />
                      </div>
                    {/if}
                    <div class="min-w-0 flex-1">
                      <div dir="auto" class="truncate text-[13px] font-medium text-ink">{artist.name}</div>
                      <div dir="auto" class="truncate text-[11.5px] text-mid">{t("Sanatçı")}</div>
                    </div>
                  </button>
                {/each}
              {/if}

              {#if quickProfiles.length > 0 && !peopleFirst}
                {@render quickPeople()}
              {/if}
            </div>
          {/if}

          <button
            type="button"
            onclick={openFullSearch}
            class="flex w-full items-center justify-between border-t border-white/[0.06] bg-white/[0.02] px-4 py-2.5 text-start text-xs text-dim transition-colors hover:bg-white/[0.06] hover:text-white"
          >
            <span dir="auto" class="truncate">{t("“{0}” için tüm sonuçları gör", quickQuery.trim())}</span>
            <span class="ms-2 shrink-0 text-[11px] text-muted">Enter ↵</span>
          </button>
        </div>
      {/if}
    </div>
  {/if}

  <!-- Right draggable spacer -->
  <div
    data-tauri-drag-region
    ondblclick={toggleMaximizeWin}
    role="presentation"
    class="h-full min-w-4 flex-1"
  ></div>

  <!-- Right actions -->
  <div class="flex shrink-0 items-center gap-1 pe-2">
    {#if spotifyStore.isAuthenticated}
      <button
        type="button"
        onclick={() => {
          if (friendsOpen) {
            tabsStore.toggleSplit();
          } else {
            appState.rightPaneMode = "friends";
            tabsStore.openNowPlayingSplit();
          }
        }}
        class="flex h-8 w-8 items-center justify-center rounded-lg transition-colors {friendsOpen
          ? 'bg-white/[0.1] text-ink'
          : 'text-mid hover:bg-white/[0.05] hover:text-ink'}"
        data-tour="friends"
        title={t("Arkadaş Etkinliği")}
        aria-label={t("Arkadaş Etkinliği")}
        aria-pressed={friendsOpen}
      >
        <Icon name="users" size={14} />
      </button>
      <NotificationsPopover {update} {onInstallUpdate} />
      <button
        type="button"
        onclick={() => tabsStore.openTab({ id: "profile", title: t("Profil"), kind: "profile" })}
        class="flex h-8 items-center gap-2 rounded-full ps-1 pe-2.5 text-[12px] font-medium transition-colors {tabsStore.activeTab?.kind === 'profile'
          ? 'bg-white/[0.1] text-ink'
          : 'bg-white/[0.045] text-dim ring-1 ring-white/[0.06] hover:bg-white/[0.09] hover:text-white'}"
        title={spotifyStore.user?.displayName ? t("Profil ({0})", spotifyStore.user.displayName) : t("Profil")}
        aria-label={t("Profil")}
      >
        {#if spotifyStore.user?.avatarUrl}
          <img
            src={cachedCoverUrl(spotifyStore.user.avatarUrl)}
            alt=""
            class="h-6 w-6 rounded-full object-cover"
          />
        {:else}
          <span class="flex h-6 w-6 items-center justify-center rounded-full bg-white/[0.08] text-ink">
            <Icon name="user" size={14} />
          </span>
        {/if}
        <span dir="auto" class="hidden max-w-24 truncate sm:inline">
          {spotifyStore.user?.displayName ?? t("Profil")}
        </span>
      </button>
    {/if}

    <button
      type="button"
      onclick={() => appState.toggleEcoMode()}
      class="flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[12px] transition-colors {appState.ecoMode
        ? 'bg-[#252822] text-[#b8d4a3]'
        : 'text-mid hover:bg-white/[0.045] hover:text-soft'}"
      title={t("Eco / Güç Tasarrufu Modu")}
    >
      <Icon name="leaf" size={14} />
      <span class="hidden lg:inline">Eco</span>
    </button>

    <button
      type="button"
      onclick={() => {
        if (tabsStore.activeTab?.kind === "settings") {
          if (tabsStore.canGoBack) tabsStore.goBack();
          else tabsStore.openTab({ id: "home", title: t("Ana Sayfa"), kind: "home" });
        } else {
          tabsStore.openTab({ id: "settings", title: t("Ayarlar"), kind: "settings" });
        }
      }}
      class="flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[12px] transition-colors {tabsStore.activeTab?.kind === 'settings'
        ? 'bg-white/[0.1] text-ink'
        : 'text-mid hover:bg-white/[0.045] hover:text-soft'}"
      data-tour="settings"
      title={t("Ayarlar")}
      aria-label={t("Ayarlar")}
    >
      <Icon name="settings" size={14} />
      <span class="hidden xl:inline">{t("Ayarlar")}</span>
    </button>
  </div>

  <!-- Integrated native window controls -->
  <div class="{IS_MAC ? 'hidden' : 'flex'} h-full shrink-0 items-stretch border-s border-white/[0.05]">
    <button
      type="button"
      onclick={minimizeWin}
      class="flex w-11 items-center justify-center text-mid transition-colors hover:bg-white/[0.06] hover:text-ink"
      title={t("Simge durumuna küçült")}
      aria-label={t("Simge durumuna küçült")}
    >
      <Icon name="win-min" size={13} />
    </button>
    <button
      type="button"
      onclick={toggleMaximizeWin}
      class="flex w-11 items-center justify-center text-mid transition-colors hover:bg-white/[0.06] hover:text-ink"
      title={isMaximized ? t("Önceki boyut") : t("Ekranı kapla")}
      aria-label={isMaximized ? t("Önceki boyut") : t("Ekranı kapla")}
    >
      <Icon name={isMaximized ? "win-restore" : "win-max"} size={12} />
    </button>
    <button
      type="button"
      onclick={closeWin}
      class="flex w-11 items-center justify-center text-mid transition-colors hover:bg-[#c42b1c] hover:text-white"
      title={t("Kapat (Eco Tray açıksa tepsiye iner)")}
      aria-label={t("Kapat")}
    >
      <Icon name="close" size={14} />
    </button>
  </div>
</header>
