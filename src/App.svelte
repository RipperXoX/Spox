<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { followCrossfade } from "./lib/background/crossfade.svelte";
  import { followEcoMode } from "./lib/background/ecoMode.svelte";
  import { followMediaKeys } from "./lib/background/mediaKeys";
  import { followMemory } from "./lib/background/memory.svelte";
  import { followPlayback } from "./lib/background/playback.svelte";
  import ActivityView from "./lib/components/ActivityView.svelte";
  import AlarmModal from "./lib/components/AlarmModal.svelte";
  import AlarmRinging from "./lib/components/AlarmRinging.svelte";
  import AlbumView from "./lib/components/AlbumView.svelte";
  import AlongBar from "./lib/components/AlongBar.svelte";
  import ArtistView from "./lib/components/ArtistView.svelte";
  import BlendModal from "./lib/components/BlendModal.svelte";
  import BlendStory from "./lib/components/BlendStory.svelte";
  import CommandPalette from "./lib/components/CommandPalette.svelte";
  import DevicesMenu from "./lib/components/DevicesMenu.svelte";
  import DownloadsView from "./lib/components/DownloadsView.svelte";
  import FullscreenPlayer from "./lib/components/FullscreenPlayer.svelte";
  import GlassLight from "./lib/components/GlassLight.svelte";
  import HomeView from "./lib/components/HomeView.svelte";
  import LibraryView from "./lib/components/LibraryView.svelte";
  import LikedView from "./lib/components/LikedView.svelte";
  import ItemMenu from "./lib/components/ItemMenu.svelte";
  import JoinRequests from "./lib/components/JoinRequests.svelte";
  import LinkModal from "./lib/components/LinkModal.svelte";
  import LoginView from "./lib/components/LoginView.svelte";
  import LyricsView from "./lib/components/LyricsView.svelte";
  import PageNotices from "./lib/components/PageNotices.svelte";
  import PlayerBar from "./lib/components/PlayerBar.svelte";
  import PlayerColumn from "./lib/components/PlayerColumn.svelte";
  import PlaylistCare from "./lib/components/PlaylistCare.svelte";
  import PlaylistModal from "./lib/components/PlaylistModal.svelte";
  import PlaylistView from "./lib/components/PlaylistView.svelte";
  import PodcastsView from "./lib/components/PodcastsView.svelte";
  import ProfileView from "./lib/components/ProfileView.svelte";
  import RecapView from "./lib/components/RecapView.svelte";
  import ReleaseNotes from "./lib/components/ReleaseNotes.svelte";
  import SearchView from "./lib/components/SearchView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import ArrangeLayer from "./lib/components/ArrangeLayer.svelte";
  import Tiles from "./lib/components/Tiles.svelte";
  import FloatingPart from "./lib/components/FloatingPart.svelte";
  import HomeSimple from "./lib/components/HomeSimple.svelte";
  import SleepMenu from "./lib/components/SleepMenu.svelte";
  import SmartListsView from "./lib/components/SmartListsView.svelte";
  import SoloistSetup from "./lib/components/SoloistSetup.svelte";
  import SongMenu from "./lib/components/SongMenu.svelte";
  import TabBar from "./lib/components/TabBar.svelte";
  import Toast from "./lib/components/Toast.svelte";
  import Tour from "./lib/components/Tour.svelte";
  import Intro from "./lib/components/Intro.svelte";
  import Welcome from "./lib/components/Welcome.svelte";
  import UpdateModal from "./lib/components/UpdateModal.svelte";
  import { errorMessage } from "./lib/errorMessage";
  import { followGames } from "./lib/gameMode";
  import { t } from "./lib/i18n";
  import {
    cachedCoverUrl,
    checkForUpdate,
    getAudioQuality,
    getListeningActivity,
    getSystemHealth,
    getTopArtistsMonth,
    getUserProfileView,
    installUpdate,
    listenPowerChanges,
    setAudioQuality,
    setEcoTrayEnabled,
    retryConnection,
    toggleMiniPlayer,
    type SystemHealth,
    type UpdateInfo,
  } from "./lib/ipc/commands";
  import { isOwnPlaylist } from "./lib/playlistOwner";
  import { shortcutFor, type ShortcutId } from "./lib/shortcuts";
  import { hasSpotifyLink } from "./lib/spotifyLink";
  import { alarmStore } from "./lib/stores/alarm.svelte";
  import { alongStore } from "./lib/stores/along.svelte";
  import { blockedStore } from "./lib/stores/blocked.svelte";
  import { appState } from "./lib/stores/app.svelte";
  import { blends } from "./lib/stores/blends.svelte";
  import { discordStore } from "./lib/stores/discord.svelte";
  import { jamStore } from "./lib/stores/jam.svelte";
  import { notificationsStore } from "./lib/stores/notifications.svelte";
  import { songRequestsStore } from "./lib/stores/songRequests.svelte";
  import { playlistEdits } from "./lib/stores/playlistEdits.svelte";
  import { spotifyStore } from "./lib/stores/spotify.svelte";
  import { END, look, START } from "./lib/stores/look.svelte";
  import { tabsStore } from "./lib/stores/tabs.svelte";

  let health = $state<SystemHealth | null>(null);
  let ecoTrayEnabled = $state(true);
  let audioQualityKbps = $state<number>(320);
  let audioQualityBusy = $state(false);
  let playerMenu = $state<"song" | "sleep" | "devices" | null>(null);
  let isOffline = $state(typeof navigator !== "undefined" ? !navigator.onLine : false);
  let playlistModalOpen = $state(false);
  let playlistModalMode = $state<"create" | "edit">("create");
  let editingPlaylistId = $state<string | null>(null);
  let editingInitialName = $state("");
  let editingInitialDesc = $state("");
  let editingInitialCover = $state<string | null>(null);
  let isSeeking = $state(false);
  let availableUpdate = $state<UpdateInfo | null>(null);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let updateModalOpen = $state(false);
  let updateErrorText = $state<string | null>(null);
  let fullscreenPlayerOpen = $state(false);

  const mainAmbientStyle = $derived.by(() => {
    // The glass theme has the light behind its panels.
    // A list shows its own colour.
    if (
      appState.calm ||
      appState.isGlass ||
      !appState.ambientTintEnabled ||
      !appState.coverTint ||
      activeKind === "playlist" ||
      activeKind === "liked"
    ) {
      return "";
    }
    const { r, g, b } = appState.coverTint;
    const at = (alpha: number) => `rgba(${r}, ${g}, ${b}, ${alpha})`;
    return `background-image: linear-gradient(180deg, ${at(0.1)}, ${at(0.075)} 80px, ${at(0.035)} 180px, ${at(0.01)} 270px, ${at(0)} 340px);`;
  });

  let onBattery = $state<boolean | null>(null);

  followPlayback(() => isSeeking);
  followCrossfade();
  followEcoMode(() => onBattery);
  followMemory(() => fullscreenPlayerOpen);

  const engineRunning = $derived(Boolean(spotifyStore.localEngine?.running));
  const activeKind = $derived(tabsStore.activeTab?.kind ?? null);

  const openLists = $derived(
    [tabsStore.activeTab, tabsStore.splitTab]
      .map((tab) => (tab?.kind === "liked" ? "liked" : tab?.kind === "playlist" ? tab.playlistId : ""))
      .join()
  );
  // The lists on the page and in the side panel. What came up empty is asked again once the engine runs.
  $effect(() => {
    const auth = spotifyStore.isAuthenticated;
    const ready = engineRunning;
    const open = openLists.split(",").filter(Boolean);
    void spotifyStore.listsVersion;
    if (!auth) return;
    untrack(() => {
      for (const id of open) {
        if (id === "liked") {
          const known = spotifyStore.likedLoaded;
          const again = known && ready && !spotifyStore.likedLoadedWithEngine && spotifyStore.likedTracks.length === 0;
          if (!known || again) void spotifyStore.loadLikedTracks(again);
        } else {
          const known = spotifyStore.playlistTracks[id];
          const again = ready && !spotifyStore.playlistLoadedWithEngine[id] && known?.length === 0;
          if (!known || again) void spotifyStore.loadPlaylistTracks(id, again);
        }
      }
    });
  });

  // Only the local engine can read the folders of the account.
  const canReadFolders = $derived(spotifyStore.isAuthenticated && engineRunning);
  $effect(() => {
    if (canReadFolders) untrack(() => void spotifyStore.loadPlaylistFolders());
  });

  /// The web view would open a dropped file in place of Spox.
  function refuseFiles(e: DragEvent) {
    if (e.dataTransfer?.types.includes("Files")) e.preventDefault();
  }

  let warmedUpCache = false;
  $effect(() => {
    const auth = spotifyStore.isAuthenticated;
    const ready = engineRunning;
    if (!auth || !ready || warmedUpCache || appState.ecoMode) return;
    warmedUpCache = true;
    const timer = setTimeout(() => {
      if (document.hidden || !spotifyStore.isAuthenticated) return;
      void getUserProfileView(false).catch(() => {});
      void getTopArtistsMonth(14).catch(() => {});
      void getListeningActivity().catch(() => {});
    }, 2200);
    return () => clearTimeout(timer);
  });

  function switchMiniPlayer() {
    void toggleMiniPlayer().catch((err) => {
      spotifyStore.showToast(t("Mini oynatıcı açılamadı: {0}", errorMessage(err)));
    });
  }

  function seekBy(ms: number) {
    const { track, progressMs } = spotifyStore.playback ?? {};
    if (track) void spotifyStore.seekTo(Math.max(0, Math.min(track.durationMs, (progressMs ?? 0) + ms)));
  }

  function zoomBy(step: number) {
    if (step) appState.nudgeUiScale(step);
    else appState.resetUiScale();
    spotifyStore.showToast(t("Arayüz ölçeği: %{0}", Math.round(appState.uiScale * 100)));
  }

  /** What the shortcuts do. Those about playback need a signed-in user. */
  const SHORTCUT_ACTIONS: Partial<Record<ShortcutId, () => unknown>> = {
    next: () => spotifyStore.next(),
    previous: () => spotifyStore.previous(),
    seekForward: () => seekBy(10_000),
    seekBack: () => seekBy(-10_000),
    volumeUp: () => spotifyStore.nudgeVolume(5),
    volumeDown: () => spotifyStore.nudgeVolume(-5),
    mute: () => spotifyStore.toggleMute(),
    shuffle: () => spotifyStore.toggleShuffle(),
    repeat: () => spotifyStore.cycleRepeat(),
    like: () => spotifyStore.likeCurrentSong(),
  };

  function runShortcut(id: ShortcutId) {
    const playback = SHORTCUT_ACTIONS[id];
    if (playback) {
      if (spotifyStore.isAuthenticated) void playback();
      return;
    }
    switch (id) {
      case "playPause":
        if (spotifyStore.isAuthenticated) void spotifyStore.togglePlayPause();
        else appState.togglePlayback();
        break;
      case "search": {
        fullscreenPlayerOpen = false;
        const input = document.getElementById("spox-search") as HTMLInputElement | null;
        input?.focus();
        input?.select();
        break;
      }
      case "palette":
        if (!playlistModalOpen && !appState.linkModal && !appState.blendModal) appState.toggleCommandPalette();
        break;
      case "back":
        tabsStore.goBack();
        break;
      case "forward":
        tabsStore.goForward();
        break;
      case "closeTab":
        if (tabsStore.activeTab && !tabsStore.activeTab.pinned) tabsStore.closeTab(tabsStore.activeTab.id);
        break;
      case "fullscreen":
        fullscreenPlayerOpen = !fullscreenPlayerOpen;
        break;
      case "mini":
        switchMiniPlayer();
        break;
      case "lyrics":
        fullscreenPlayerOpen = false;
        look.toggle("lyrics");
        break;
      case "panel":
        look.toggleSide();
        break;
      case "zoomIn":
        zoomBy(0.05);
        break;
      case "zoomOut":
        zoomBy(-0.05);
        break;
      case "zoomReset":
        zoomBy(0);
        break;
      case "shortcuts":
        appState.settingsSection = "keys";
        openPage("settings");
        break;
      case "home":
      case "library":
      case "liked":
      case "downloads":
      case "activity":
      case "podcasts":
      case "settings":
        openPage(id);
    }
  }

  const PAGE_TITLES = {
    home: t("Ana Sayfa"),
    library: t("Kitaplığın"),
    liked: t("Beğenilenler"),
    downloads: t("İndirilenler"),
    activity: t("Etkinlik"),
    podcasts: t("Podcastler"),
    settings: t("Ayarlar"),
  };

  function openPage(id: keyof typeof PAGE_TITLES) {
    fullscreenPlayerOpen = false;
    tabsStore.openTab({ id, title: PAGE_TITLES[id], kind: id });
  }

  $effect(() => {
    void spotifyStore.playlists;
    if (spotifyStore.localEngine?.connection === "connected") untrack(() => void blends.gather());
  });

  onMount(() => {
    appState.applyUiScale();
    const unfollowRequests = songRequestsStore.follow();
    const unfollowGames = followGames({
      get: () => (spotifyStore.muted ? 0 : spotifyStore.lastVolume),
      set: (volume) => void spotifyStore.changeVolume(volume),
    });
    notificationsStore.watchedLists = () =>
      spotifyStore.playlists
        .map((p) => ({ id: p.id, name: p.name, owned: isOwnPlaylist(p.ownerName), shared: p.collaborative }))
        .filter((p) => p.owned || p.shared)
        .map(({ id, name, owned }) => ({ id, name, owned }));
    void getSystemHealth().then((res) => {
      health = res;
      ecoTrayEnabled = res.ecoTrayEnabled;
      onBattery = res.onBattery;
    });
    void getAudioQuality().then((kbps) => {
      audioQualityKbps = kbps;
    });
    void spotifyStore.bootstrap();

    // Quiet background update check 5s after startup (non-blocking, silent if offline), and again
    // now and then, because Spox may run for days.
    const lookForUpdate = () => {
      void checkForUpdate()
        .then((info) => {
          if (info) availableUpdate = info;
        })
        .catch(() => {});
    };
    const updateCheckTimer = setTimeout(lookForUpdate, 5000);
    const updateCheckInterval = setInterval(lookForUpdate, 6 * 3_600_000);

    let disposed = false;
    let unlistenPower: (() => void) | null = null;
    const unwatchAlarm = alarmStore.watch();
    const unwatchAlong = alongStore.watch();
    const unwatchBlocked = blockedStore.watch();
    const unwatchJam = jamStore.watch();
    const unwatchDiscord = discordStore.watch();

    void listenPowerChanges((power) => {
      onBattery = power.onBattery;
    }).then((fn) => {
      if (disposed) fn();
      else unlistenPower = fn;
    });

    const unlistenMediaKeys = followMediaKeys();

    const onVisibilityChange = () => {
      if (!document.hidden && spotifyStore.isAuthenticated) {
        void spotifyStore.refreshPlayback();
      }
    };
    document.addEventListener("visibilitychange", onVisibilityChange);

    const onStorageSync = (e: StorageEvent) => {
      if (e.key === "spox:likeSync" && e.newValue) spotifyStore.applyLikeSync(e.newValue);
    };
    window.addEventListener("storage", onStorageSync);

    const onOnline = () => {
      isOffline = false;
      spotifyStore.showToast(t("İnternet bağlantısı geri geldi"));
      if (spotifyStore.isAuthenticated) {
        void retryConnection();
        void spotifyStore.loadAuthenticatedData(false);
        void spotifyStore.refreshPlayback();
        spotifyStore.retryFailedLists();
      }
    };
    const onOffline = () => {
      isOffline = true;
    };
    window.addEventListener("online", onOnline);
    window.addEventListener("offline", onOffline);

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && (playerMenu === "devices" || playerMenu === "sleep")) {
        playerMenu = null;
        return;
      }
      const target = e.target as HTMLElement | null;
      const isTyping =
        target?.tagName === "INPUT" || target?.tagName === "TEXTAREA" || target?.isContentEditable;
      const modalOpen =
        appState.commandPaletteOpen ||
        playlistModalOpen ||
        appState.releaseNotesOpen ||
        appState.alarmModal ||
        appState.tourOpen ||
        appState.welcomeOpen ||
        Boolean(blends.story || appState.linkModal || appState.blendModal || appState.soloistSetup || appState.playlistCare);
      const shortcut = shortcutFor(e, {
        fullscreen: fullscreenPlayerOpen,
        busy: Boolean(isTyping || modalOpen),
      });
      // Those of the full screen player are its own.
      if (!shortcut || shortcut.startsWith("fs")) return;
      if (shortcut === "playPause" && (playerMenu === "devices" || playerMenu === "sleep")) return;
      e.preventDefault();
      runShortcut(shortcut);
    };
    window.addEventListener("keydown", onKeyDown);

    // A Spotify link pasted anywhere outside a text field opens right away.
    const onPaste = (e: ClipboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest?.("input, textarea, [contenteditable='true']")) return;
      if (appState.commandPaletteOpen || playlistModalOpen || appState.linkModal || appState.blendModal || appState.soloistSetup || appState.playlistCare) return;
      const text = e.clipboardData?.getData("text") ?? "";
      if (!spotifyStore.isAuthenticated || !hasSpotifyLink(text)) return;
      e.preventDefault();
      appState.linkModal = { link: text.trim() };
    };
    window.addEventListener("paste", onPaste);
    return () => {
      disposed = true;
      window.removeEventListener("paste", onPaste);
      clearTimeout(updateCheckTimer);
      clearInterval(updateCheckInterval);
      window.removeEventListener("online", onOnline);
      unfollowRequests();
      unfollowGames();
      window.removeEventListener("offline", onOffline);
      window.removeEventListener("storage", onStorageSync);
      window.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("visibilitychange", onVisibilityChange);
      unlistenPower?.();
      unlistenMediaKeys();
      unwatchAlarm();
      unwatchAlong();
      unwatchBlocked();
      unwatchJam();
      unwatchDiscord();
    };
  });

  async function handleToggleEcoTray() {
    const next = !ecoTrayEnabled;
    ecoTrayEnabled = next;
    await setEcoTrayEnabled(next);
  }

  async function handleSetAudioQuality(kbps: number) {
    if (audioQualityBusy || audioQualityKbps === kbps) return;
    audioQualityBusy = true;
    try {
      const applied = await setAudioQuality(kbps);
      audioQualityKbps = applied;
      await spotifyStore.refreshPlayback();
      spotifyStore.showToast(t("Ses kalitesi {0} kbps olarak ayarlandı", applied));
    } catch (err) {
      spotifyStore.errorMessage = errorMessage(err);
    } finally {
      audioQualityBusy = false;
    }
  }

  function openPlaylistModal(playlist?: { id: string; name: string; description: string; coverUrl: string | null }) {
    playlistModalMode = playlist ? "edit" : "create";
    editingPlaylistId = playlist?.id ?? null;
    editingInitialName = playlist?.name ?? "";
    editingInitialDesc = playlist?.description ?? "";
    editingInitialCover = playlist?.coverUrl ?? null;
    playlistModalOpen = true;
  }

  async function handlePlaylistModalSubmit(data: {
    name: string;
    description: string;
    isPublic?: boolean;
    cover?: string | null;
  }) {
    let targetId: string | null = null;
    if (playlistModalMode === "create") {
      const created = await playlistEdits.create(
        data.name,
        data.description,
        Boolean(data.isPublic)
      );
      targetId = created.id;
      tabsStore.openPlaylistTab(created);
      // Trying again after a failed cover must not create the list twice.
      playlistModalMode = "edit";
      editingPlaylistId = created.id;
    } else if (editingPlaylistId) {
      targetId = editingPlaylistId;
      await playlistEdits.rename(
        editingPlaylistId,
        data.name,
        data.description,
        data.isPublic
      );
      tabsStore.renamePlaylistTab(editingPlaylistId, data.name);
    }
    if (targetId && data.cover !== undefined) {
      try {
        await playlistEdits.setCover(targetId, data.cover);
      } catch (err) {
        throw new Error(t("Liste kaydedildi, kapak değişmedi: {0}", errorMessage(err)));
      }
    }
  }

  async function handleCheckForUpdate() {
    if (checkingUpdate || installingUpdate) return;
    checkingUpdate = true;
    try {
      const info = await checkForUpdate();
      availableUpdate = info;
      if (info) {
        spotifyStore.showToast(t("Yeni sürüm bulundu: v{0}", info.version));
      } else {
        spotifyStore.showToast(t("Spox güncel!"));
      }
    } catch (err) {
      spotifyStore.errorMessage = errorMessage(err);
    } finally {
      checkingUpdate = false;
    }
  }

  async function handleInstallUpdate() {
    if (installingUpdate) return;
    updateModalOpen = true;
    updateErrorText = null;
    installingUpdate = true;
    try {
      await installUpdate();
    } catch (err) {
      installingUpdate = false;
      updateErrorText = errorMessage(err);
      spotifyStore.errorMessage = errorMessage(err);
    }
  }
</script>

<svelte:window ondragover={refuseFiles} ondrop={refuseFiles} />

<GlassLight tint={appState.coverTint} />

<div
  class="{fullscreenPlayerOpen
    ? 'hidden'
    : 'flex'} spox-clear relative h-screen w-screen flex-col overflow-hidden bg-page text-ink {appState.calm
    ? 'eco-mode'
    : ''}"
>
  <TabBar update={availableUpdate} onInstallUpdate={() => void handleInstallUpdate()} />

  {#if appState.playerPosition === "top"}
    {@render playerBar()}
  {/if}

  <AlongBar />

  <div class="spox-shell {look.playerOverPage ? "under-player" : ""} flex min-h-0 flex-1 overflow-hidden px-2 pb-2">
    {#if appState.playerPosition === START}<div class="me-2 flex shrink-0">{@render playerBar()}</div>{/if}
    {#if look.sidebar === START}{@render sidebar()}{/if}
    <Tiles>
      {#snippet page()}
      <section
        data-part="page"
        class="spox-page flex min-h-0 flex-1 flex-col overflow-clip rounded-2xl bg-card px-7 py-6"
        style={mainAmbientStyle}
      >
        <PageNotices {isOffline} update={availableUpdate} installing={installingUpdate} onInstall={() => void handleInstallUpdate()} />

        {#if spotifyStore.bootstrapping && !(spotifyStore.knownFromDisk && activeKind === "home")}
          <div class="flex flex-1 items-center justify-center text-xs text-muted">
            {t("Yükleniyor...")}
          </div>
        {:else if !spotifyStore.isAuthenticated && tabsStore.activeTab?.kind !== "settings"}
          <LoginView />
        {:else}
          {#key tabsStore.activeTabId}
            <div class="spox-view-enter flex min-h-0 flex-1 flex-col">
            {#if tabsStore.activeTab?.kind === "liked"}
              <LikedView />
            {:else if tabsStore.activeTab?.kind === "playlist" && tabsStore.activeTab.playlistId}
              <PlaylistView tab={tabsStore.activeTab} pid={tabsStore.activeTab.playlistId} onEdit={openPlaylistModal} />
            {:else if tabsStore.activeTab?.kind === "artist" && tabsStore.activeTab.entityId}
              {#key tabsStore.activeTab.entityId}
                <ArtistView artistId={tabsStore.activeTab.entityId} />
              {/key}
            {:else if tabsStore.activeTab?.kind === "album" && tabsStore.activeTab.entityId}
              {#key tabsStore.activeTab.entityId}
                <AlbumView albumId={tabsStore.activeTab.entityId} />
              {/key}
            {:else if tabsStore.activeTab?.kind === "podcasts"}
              <PodcastsView />
            {:else if tabsStore.activeTab?.kind === "activity"}
              <ActivityView />
            {:else if tabsStore.activeTab?.kind === "profile"}
              <ProfileView />
            {:else if tabsStore.activeTab?.kind === "user-profile" && tabsStore.activeTab.entityId}
              {#key tabsStore.activeTab.entityId}
                <ProfileView userId={tabsStore.activeTab.entityId} name={tabsStore.activeTab.title} />
              {/key}
            {:else if tabsStore.activeTab?.kind === "downloads"}
              <DownloadsView />
            {:else if tabsStore.activeTab?.kind === "smart"}
              <SmartListsView />
            {:else if tabsStore.activeTab?.kind === "recap"}
              <RecapView />
            {:else if tabsStore.activeTab?.kind === "library"}
              <LibraryView onCreatePlaylist={() => openPlaylistModal()} />
            {:else if tabsStore.activeTab?.kind === "lyrics"}
              <LyricsView covered={fullscreenPlayerOpen} />
            {:else if tabsStore.activeTab?.kind === "search"}
              <SearchView />
            {:else if tabsStore.activeTab?.kind === "settings"}
              <SettingsView
                {health}
                {ecoTrayEnabled}
                {audioQualityKbps}
                {audioQualityBusy}
                {availableUpdate}
                {checkingUpdate}
                {installingUpdate}
                onToggleEcoTray={() => void handleToggleEcoTray()}
                onSetAudioQuality={(kbps) => void handleSetAudioQuality(kbps)}
                onCheckForUpdate={() => void handleCheckForUpdate()}
                onInstallUpdate={() => void handleInstallUpdate()}
              />
            {:else if tabsStore.activeTab?.kind === "foryou"}
              <HomeView {health} covers />
            {:else if look.views.home === "simple"}
              <HomeSimple onCreatePlaylist={() => openPlaylistModal()} />
            {:else}
              <HomeView {health} onCreatePlaylist={() => openPlaylistModal()} />
            {/if}
            </div>
          {/key}
        {/if}
      </section>
      {/snippet}
    </Tiles>
    {#if look.sidebar === END}{@render sidebar()}{/if}
    {#if appState.playerPosition === END}<div class="ms-2 flex shrink-0">{@render playerBar()}</div>{/if}
  </div>

  {#if appState.playerPosition === "bottom"}
    {@render playerBar()}
  {/if}
</div>

{#if !fullscreenPlayerOpen}
  {#each look.at("float") as id (id)}
    <FloatingPart {id} />
  {/each}
  <ArrangeLayer />
{/if}

<CommandPalette />
<LinkModal />
<ItemMenu />
{#if appState.blendModal}
  <BlendModal onClose={() => (appState.blendModal = false)} />
{/if}
{#if blends.story}
  {@const { playlistId, name } = blends.story}
  {@const blend = blends.of(playlistId)}
  {#if blend}
    <BlendStory {playlistId} {name} {blend} onClose={() => (blends.story = null)} />
  {/if}
{/if}
{#if appState.alarmModal}
  <AlarmModal onClose={() => (appState.alarmModal = false)} />
{/if}
<Welcome />
<Intro />
<Tour />
<ReleaseNotes version={health?.version ?? null} />
{#if appState.playlistCare}
  {@const care = appState.playlistCare}
  {#key care}
    <PlaylistCare
      playlistId={care.id}
      name={care.name}
      canEdit={care.canEdit}
      gone={care.gone}
      page={care.page}
      onClose={() => (appState.playlistCare = null)}
    />
  {/key}
{/if}
{#if appState.soloistSetup}
  <SoloistSetup update={appState.soloistSetup === "update"} onClose={() => (appState.soloistSetup = null)} />
{/if}

<PlaylistModal
  open={playlistModalOpen}
  mode={playlistModalMode}
  initialName={editingInitialName}
  initialDescription={editingInitialDesc}
  initialCoverUrl={editingInitialCover ? cachedCoverUrl(editingInitialCover) : null}
  coverRemovable={!editingInitialCover?.includes("mosaic.scdn.co")}
  onClose={() => (playlistModalOpen = false)}
  onSubmit={handlePlaylistModalSubmit}
/>

<Toast />
{#if !(look.sideOpen && appState.rightPaneMode === "jam")}
  <JoinRequests floating />
{/if}

<UpdateModal
  open={updateModalOpen}
  update={availableUpdate}
  installing={installingUpdate}
  errorText={updateErrorText}
  onInstall={() => void handleInstallUpdate()}
  onClose={() => {
    if (!installingUpdate) updateModalOpen = false;
  }}
/>

<FullscreenPlayer
  open={fullscreenPlayerOpen}
  onClose={() => (fullscreenPlayerOpen = false)}
/>

<AlarmRinging />

{#if playerMenu === "sleep"}
  <SleepMenu onClose={() => (playerMenu = null)} />
{:else if playerMenu === "devices"}
  <DevicesMenu onClose={() => (playerMenu = null)} />
{:else if playerMenu === "song" && spotifyStore.playback?.track}
  <SongMenu
    track={spotifyStore.playback.track}
    onClose={() => (playerMenu = null)}
    onCreatePlaylist={() => openPlaylistModal()}
  />
{/if}

{#snippet sidebar()}
  {#if appState.layout !== "zen"}
    <Sidebar onCreatePlaylist={() => openPlaylistModal()} />
  {/if}
{/snippet}

{#snippet playerBar()}
  {@const Player = look.playerAtSide ? PlayerColumn : PlayerBar}
  <Player
    bind:menu={playerMenu}
    bind:seeking={isSeeking}
    onFullscreen={() => (fullscreenPlayerOpen = true)}
    onMini={switchMiniPlayer}
  />
{/snippet}
