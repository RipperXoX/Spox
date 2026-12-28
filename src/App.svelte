<script lang="ts">
  import { t } from "./lib/i18n";
  import { onMount, untrack } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import TabBar from "./lib/components/TabBar.svelte";
  import ConnectionBanner from "./lib/components/ConnectionBanner.svelte";
  import CommandPalette from "./lib/components/CommandPalette.svelte";
  import LoginView from "./lib/components/LoginView.svelte";
  import TrackList from "./lib/components/TrackList.svelte";
  import LyricsView from "./lib/components/LyricsView.svelte";
  import HomeView from "./lib/components/HomeView.svelte";
  import LibraryView from "./lib/components/LibraryView.svelte";
  import ActivityView from "./lib/components/ActivityView.svelte";
  import DownloadsView from "./lib/components/DownloadsView.svelte";
  import ProfileView from "./lib/components/ProfileView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import NowPlayingInfoPanel from "./lib/components/NowPlayingInfoPanel.svelte";
  import FriendActivityPanel from "./lib/components/FriendActivityPanel.svelte";
  import QueuePanel from "./lib/components/QueuePanel.svelte";
  import PodcastsView from "./lib/components/PodcastsView.svelte";
  import SearchView from "./lib/components/SearchView.svelte";
  import ArtistView from "./lib/components/ArtistView.svelte";
  import AlbumView from "./lib/components/AlbumView.svelte";
  import LinkModal from "./lib/components/LinkModal.svelte";
  import PlaylistModal from "./lib/components/PlaylistModal.svelte";
  import PlaylistPeople from "./lib/components/PlaylistPeople.svelte";
  import ReleaseNotes from "./lib/components/ReleaseNotes.svelte";
  import PlaylistCare from "./lib/components/PlaylistCare.svelte";
  import RecapView from "./lib/components/RecapView.svelte";
  import SmartListsView from "./lib/components/SmartListsView.svelte";
  import SoloistSetup from "./lib/components/SoloistSetup.svelte";
  import UpdateModal from "./lib/components/UpdateModal.svelte";
  import FullscreenPlayer from "./lib/components/FullscreenPlayer.svelte";
  import GlassLight from "./lib/components/GlassLight.svelte";
  import PlaylistBackdrop from "./lib/components/PlaylistBackdrop.svelte";
  import PlaylistCover from "./lib/components/PlaylistCover.svelte";
  import PlayTimesItem from "./lib/components/PlayTimesItem.svelte";
  import SidebarPlaylists from "./lib/components/SidebarPlaylists.svelte";
  import { toCoverImage } from "./lib/coverImage";
  import { errorMessage } from "./lib/errorMessage";
  import { IS_MAC } from "./lib/platform";
  import { shortcutFor, withKeys, type ShortcutId } from "./lib/shortcuts";
  import { hasSpotifyLink } from "./lib/spotifyLink";
  import Icon, { type IconName } from "./lib/components/Icon.svelte";
  import { appState, type RightPaneMode, type LayoutProfile } from "./lib/stores/app.svelte";
  import { tabsStore } from "./lib/stores/tabs.svelte";
  import { notificationsStore } from "./lib/stores/notifications.svelte";
  import { songRequestsStore } from "./lib/stores/songRequests.svelte";
  import { followGames } from "./lib/gameMode";
  import { spotifyStore } from "./lib/stores/spotify.svelte";
  import {
    cachedCoverUrl,
    checkForUpdate,
    extractCoverTint,
    getAudioQuality,
    getDiscordRpcEnabled,
    getListeningActivity,
    getSystemHealth,
    getTopArtistsMonth,
    getUserProfileView,
    installUpdate,
    listenMediaKeys,
    listenPowerChanges,
    setAudioQuality,
    setDiscordRpcEnabled,
    setDiscordRpcPaused,
    setEcoQuality,
    setEcoTrayEnabled,
    setPlaylistFollowed,
    retryConnection,
    setFadeSeconds,
    setWebSdkState,
    syncOsMedia,
    toggleMiniPlayer,
    endLowMemory,
    collectGarbage,
    freeBrowserMemory,
    isTauriRuntime,
    trimMemory,
    type SystemHealth,
    type UpdateInfo,
  } from "./lib/ipc/commands";

  const BACKGROUND_CLEANUP_MS = 20_000;
  const LEFT_PAGES_MS = 8_000;

  let health = $state<SystemHealth | null>(null);
  let ecoTrayEnabled = $state(true);
  let discordRpcEnabled = $state(false);
  let audioQualityKbps = $state<number>(320);
  let audioQualityBusy = $state(false);
  let devicesPanelOpen = $state(false);
  let sleepPanelOpen = $state(false);
  let trackMenuOpen = $state(false);
  let trackMenuShowPlaylists = $state(false);
  let trackMenuPlaylistQuery = $state("");
  let playlistMenuOpen = $state(false);
  const CARE_PAGES = ["copies", "clean"] as const;
  let isOffline = $state(typeof navigator !== "undefined" ? !navigator.onLine : false);
  let confirmRemovePlaylistId = $state<string | null>(null);

  async function handleTogglePlaylistInLibrary(pid: string, currentlyInLibrary: boolean) {
    if (currentlyInLibrary && confirmRemovePlaylistId !== pid) {
      confirmRemovePlaylistId = pid;
      spotifyStore.showToast(t("Onaylamak için tekrar tıklayın"));
      setTimeout(() => {
        if (confirmRemovePlaylistId === pid) confirmRemovePlaylistId = null;
      }, 4000);
      return;
    }
    confirmRemovePlaylistId = null;
    try {
      await setPlaylistFollowed(pid, !currentlyInLibrary);
      if (currentlyInLibrary) {
        spotifyStore.playlists = spotifyStore.playlists.filter((p) => p.id !== pid);
        spotifyStore.showToast(t("Liste kitaplıktan kaldırıldı"));
        tabsStore.closeTab(`playlist:${pid}`);
      } else {
        spotifyStore.showToast(t("Liste kitaplığa eklendi"));
        void spotifyStore.loadAuthenticatedData(true);
      }
    } catch (e) {
      spotifyStore.showToast(t("Liste güncellenemedi: {0}", errorMessage(e)));
    }
  }
  let lastTintUrl = $state<string | null>(null);
  let playlistModalOpen = $state(false);
  let playlistModalMode = $state<"create" | "edit">("create");
  let editingPlaylistId = $state<string | null>(null);
  let editingInitialName = $state("");
  let editingInitialDesc = $state("");
  let editingInitialCover = $state<string | null>(null);
  let isSeeking = $state(false);
  let seekDraftMs = $state(0);
  let isDraggingVolume = $state(false);
  let volumeDraft = $state(70);
  let availableUpdate = $state<UpdateInfo | null>(null);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let updateDismissed = $state(false);
  let updateModalOpen = $state(false);
  let updateErrorText = $state<string | null>(null);
  let fullscreenPlayerOpen = $state(false);

  const likedContextUri = $derived(
    spotifyStore.user?.id ? `spotify:user:${spotifyStore.user.id}:collection` : undefined
  );

  function isOwnedPlaylist(ownerName?: string): boolean {
    if (!ownerName || !spotifyStore.user) return false;
    return ownerName === spotifyStore.user.id || ownerName === spotifyStore.user.displayName;
  }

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

  const layouts: { id: LayoutProfile; label: string }[] = [
    { id: "classic", label: t("Klasik") },
    { id: "compact", label: t("Kompakt") },
    { id: "zen", label: "Zen" },
  ];

  const engineRunning = $derived(Boolean(spotifyStore.localEngine?.running));
  const activeKind = $derived(tabsStore.activeTab?.kind ?? null);
  const activePlaylistId = $derived(tabsStore.activeTab?.playlistId ?? null);
  const splitKind = $derived(tabsStore.splitTab?.kind ?? null);
  const splitPlaylistId = $derived(tabsStore.splitTab?.playlistId ?? null);

  // Reads everything that moves the end of the song: a seek, a pause, the next song.
  $effect(() => {
    void spotifyStore.followSongForSleep().catch(() => {});
  });

  $effect(() => {
    const auth = spotifyStore.isAuthenticated;
    const ready = engineRunning;
    const aKind = activeKind;
    const aPid = activePlaylistId;
    const sKind = splitKind;
    const sPid = splitPlaylistId;
    void spotifyStore.listsVersion;
    if (!auth) return;

    untrack(() => {
      if (aKind === "playlist" && aPid) {
        const existing = spotifyStore.playlistTracks[aPid];
        const loadedWithEng = Boolean(spotifyStore.playlistLoadedWithEngine[aPid]);
        if (!existing) {
          void spotifyStore.loadPlaylistTracks(aPid, false);
        } else if (ready && !loadedWithEng && existing.length === 0) {
          void spotifyStore.loadPlaylistTracks(aPid, true);
        }
      } else if (aKind === "liked") {
        if (!spotifyStore.likedLoaded) {
          void spotifyStore.loadLikedTracks(false);
        } else if (ready && !spotifyStore.likedLoadedWithEngine && spotifyStore.likedTracks.length === 0) {
          void spotifyStore.loadLikedTracks(true);
        }
      }

      if (sKind === "playlist" && sPid) {
        const existing = spotifyStore.playlistTracks[sPid];
        const loadedWithEng = Boolean(spotifyStore.playlistLoadedWithEngine[sPid]);
        if (!existing) {
          void spotifyStore.loadPlaylistTracks(sPid, false);
        } else if (ready && !loadedWithEng && existing.length === 0) {
          void spotifyStore.loadPlaylistTracks(sPid, true);
        }
      } else if (sKind === "liked") {
        if (!spotifyStore.likedLoaded) {
          void spotifyStore.loadLikedTracks(false);
        } else if (ready && !spotifyStore.likedLoadedWithEngine && spotifyStore.likedTracks.length === 0) {
          void spotifyStore.loadLikedTracks(true);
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

  // Extract subtle, soft album tint in Rust when cover changes (skipped in Eco Mode).
  $effect(() => {
    const coverUrl = spotifyStore.playback?.track?.albumImageUrl ?? null;
    if (!coverUrl) {
      lastTintUrl = null;
      appState.coverTint = null;
      return;
    }
    if (appState.ecoMode) return;
    if (coverUrl === lastTintUrl) return;
    lastTintUrl = coverUrl;
    void extractCoverTint(coverUrl).then((tint) => {
      if (lastTintUrl === coverUrl) {
        appState.coverTint = tint;
      }
    });
  });

  // Lightweight local progress ticker: completely sleeps via visibilitychange when hidden (0% CPU).
  $effect(() => {
    const isPlaying = Boolean(spotifyStore.playback?.isPlaying);
    if (!isPlaying) return;
    const stepMs = appState.calm ? 1000 : 400;
    let lastTick = performance.now();
    let id: ReturnType<typeof setInterval> | null = null;

    const startTicker = () => {
      if (id || document.hidden) return;
      lastTick = performance.now();
      const tick = () => {
        const now = performance.now();
        const delta = Math.max(0, Math.min(2000, Math.round(now - lastTick)));
        lastTick = now;
        if (
          document.hidden ||
          isSeeking ||
          !spotifyStore.playback?.track ||
          !spotifyStore.playback.isPlaying
        ) {
          return;
        }
        // Counting on alone would drift, and miss all the time that the window was hidden.
        const nextMs = spotifyStore.playerPositionMs ?? spotifyStore.playback.progressMs + delta;
        spotifyStore.playback.progressMs = Math.min(nextMs, spotifyStore.playback.track.durationMs);
      };
      untrack(tick);
      id = setInterval(tick, stepMs);
    };

    const onVis = () => {
      if (document.hidden) {
        if (id) {
          clearInterval(id);
          id = null;
        }
      } else {
        startTicker();
      }
    };

    startTicker();
    document.addEventListener("visibilitychange", onVis);
    return () => {
      if (id) clearInterval(id);
      document.removeEventListener("visibilitychange", onVis);
    };
  });

  // Reusable full memory cleanup: prunes inactive JS caches, shrinks SQLite, and trims Win32 working set.
  function runMemoryCleanup() {
    const keepPlaylists = new Set<string>();
    if (tabsStore.activeTab?.kind === "playlist" && tabsStore.activeTab.playlistId) {
      keepPlaylists.add(tabsStore.activeTab.playlistId);
    }
    if (tabsStore.splitTab?.kind === "playlist" && tabsStore.splitTab.playlistId) {
      keepPlaylists.add(tabsStore.splitTab.playlistId);
    }
    const keepSearch =
      tabsStore.activeTab?.kind === "search" || tabsStore.splitTab?.kind === "search";
    spotifyStore.pruneInactiveMemory(keepPlaylists, keepSearch);
    collectGarbage();
    // The DRM player runs inside the browser, so it is left alone while it plays.
    if (!spotifyStore.isWebSdkPlaying) {
      void trimMemory();
      freeBrowserMemory();
    }
    appState.markMemoryCleaned();
  }

  // Keep `.eco-mode` synchronized on <html> so overlays (F11, modals) also get Eco CSS optimizations.
  $effect(() => {
    if (typeof document === "undefined") return;
    document.documentElement.classList.toggle("eco-mode", appState.calm);
  });

  // When entering F11 mode, the background app shell is hidden (display: none); trim unused RAM shortly after.
  $effect(() => {
    if (!fullscreenPlayerOpen) return;
    const t = setTimeout(() => {
      runMemoryCleanup();
    }, 500);
    return () => clearTimeout(t);
  });

  // Eco actions. Each one follows its own switch, also when that is flipped while Eco is on or
  // when Spox starts with Eco on. None of them overwrites a setting the user chose.
  $effect(() => {
    void setEcoQuality(appState.ecoMode && appState.ecoLowerBitrate).catch(() => {});
  });

  $effect(() => {
    void setDiscordRpcPaused(appState.ecoMode && appState.ecoPauseDiscord).catch(() => {});
  });

  $effect(() => {
    const zen = appState.ecoMode && appState.ecoAutoZen;
    untrack(() => appState.setEcoZen(zen));
  });

  let paneBeforeEco: typeof appState.rightPaneMode | null = null;
  $effect(() => {
    const minimal = appState.ecoMode && appState.ecoMinimalPanels;
    untrack(() => {
      if (minimal) {
        paneBeforeEco = appState.rightPaneMode;
        appState.rightPaneMode = "queue";
        if (tabsStore.activeTab?.kind === "lyrics") {
          tabsStore.openTab({ id: "home", title: t("Ana Sayfa"), kind: "home" });
        }
      } else if (paneBeforeEco) {
        if (appState.rightPaneMode === "queue") appState.rightPaneMode = paneBeforeEco;
        paneBeforeEco = null;
      }
    });
  });

  $effect(() => {
    if (!appState.ecoMode || !appState.ecoTrimMemory) return;
    const t = setTimeout(() => runMemoryCleanup(), 350);
    return () => clearTimeout(t);
  });

  let onBattery = $state<boolean | null>(null);
  $effect(() => {
    const battery = onBattery;
    // Turning the switch on while already on battery counts too.
    void appState.ecoAutoBattery;
    if (battery !== null) untrack(() => appState.applyPowerSource(battery));
  });

  // Closing the window hides it while the official DRM player plays in it. Otherwise the whole
  // WebView can go, which frees its memory.
  $effect(() => {
    void setWebSdkState(spotifyStore.isWebSdkLoaded, spotifyStore.isWebSdkPlaying);
  });

  $effect(() => {
    void setFadeSeconds(appState.crossfadeSeconds).catch(() => {});
  });

  // Fades the songs of the official players out and in. Spox's own engine does it by itself.
  let crossfadeActiveForUri: string | null = null;
  let crossfadeRestoreVol: number | null = null;
  let crossfadeEnds = false;
  let crossfadeInUri: string | null = null;
  let crossfadeVolumePick = 0;
  $effect(() => {
    const cfSec = spotifyStore.audioEngineMode === "native" ? 0 : appState.crossfadeSeconds;
    const pb = spotifyStore.playback;
    const tr = pb?.track;
    // A volume the user picks during the fade is the one to keep.
    if (crossfadeRestoreVol !== null && spotifyStore.volumePicks !== crossfadeVolumePick) {
      crossfadeVolumePick = spotifyStore.volumePicks;
      crossfadeRestoreVol = spotifyStore.muted ? 0 : spotifyStore.lastVolume;
    }
    // The song came to its end, so the next one comes up from quiet.
    if (crossfadeRestoreVol !== null && crossfadeEnds && tr && tr.uri !== crossfadeActiveForUri) {
      crossfadeInUri = tr.uri;
      crossfadeActiveForUri = tr.uri;
      crossfadeEnds = false;
    }
    if (crossfadeRestoreVol !== null && crossfadeInUri !== null) {
      const progress = pb?.progressMs ?? 0;
      const wayInMs = cfSec * 1000;
      if (tr?.uri === crossfadeInUri && progress < wayInMs) {
        const vol = Math.round(crossfadeRestoreVol * Math.max(0.08, progress / wayInMs));
        void spotifyStore.changeVolume(vol, { remember: false });
        return;
      }
      crossfadeInUri = null;
      crossfadeActiveForUri = null;
    }
    if (crossfadeRestoreVol !== null && (cfSec <= 0 || tr?.uri !== crossfadeActiveForUri)) {
      const restore = crossfadeRestoreVol;
      crossfadeRestoreVol = null;
      crossfadeActiveForUri = null;
      crossfadeEnds = false;
      void spotifyStore.changeVolume(restore);
    }
    // Only for music that plays here. A song on repeat and a podcast have no next song.
    if (
      cfSec <= 0 ||
      !pb?.isPlaying ||
      !tr ||
      tr.durationMs < cfSec * 1000 + 8000 ||
      !spotifyStore.playsHere ||
      spotifyStore.repeatMode === "track" ||
      tr.uri.startsWith("spotify:episode:")
    ) {
      return;
    }
    const remainingMs = tr.durationMs - pb.progressMs;
    const cfMs = cfSec * 1000;
    if (remainingMs > 0 && remainingMs <= cfMs) {
      if (crossfadeActiveForUri !== tr.uri) {
        crossfadeActiveForUri = tr.uri;
        crossfadeRestoreVol = spotifyStore.muted ? 0 : spotifyStore.lastVolume;
        crossfadeVolumePick = spotifyStore.volumePicks;
      }
      const baseVol = crossfadeRestoreVol ?? spotifyStore.lastVolume;
      const ratio = Math.max(0.08, remainingMs / cfMs);
      const nextVol = Math.round(baseVol * ratio);
      if (baseVol > 0) {
        void spotifyStore.changeVolume(nextVol, { remember: false });
      }
      // The next song follows by itself. Asking for it as well could skip one.
      crossfadeEnds = remainingMs <= 1500;
    } else if (crossfadeRestoreVol !== null && crossfadeActiveForUri === tr.uri && remainingMs > cfMs + 1500) {
      const restore = crossfadeRestoreVol;
      crossfadeRestoreVol = null;
      crossfadeActiveForUri = null;
      void spotifyStore.changeVolume(restore);
    }
  });

  // A window nobody sees needs little memory. The DRM player is left alone while it plays.
  function onWindowHidden(hidden: boolean) {
    if (!hidden) {
      endLowMemory();
      return;
    }
    if (appState.ecoTrimMemory) runMemoryCleanup();
    if (!spotifyStore.isWebSdkPlaying) freeBrowserMemory(true);
  }

  $effect(() => {
    const onVisibility = () => onWindowHidden(document.hidden);
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  });

  // On Windows the page stays "visible" while its window is minimized, so the window is asked.
  $effect(() => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    let minimized = false;
    const unlisten = win.onResized(async () => {
      const now = await win.isMinimized().catch(() => minimized);
      if (now === minimized) return;
      minimized = now;
      onWindowHidden(now);
    });
    return () => void unlisten.then((stop) => stop()).catch(() => {});
  });

  // Most of the time Spox plays behind other windows. What it holds then for quick drawing can go:
  // measured, 145 MB become about 50, and coming back is not slower.
  $effect(() => {
    if (!isTauriRuntime() || appState.autoMemoryCleanMinutes <= 0) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const unlisten = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      clearTimeout(timer);
      if (!focused) timer = setTimeout(runMemoryCleanup, BACKGROUND_CLEANUP_MS);
    });
    return () => {
      clearTimeout(timer);
      void unlisten.then((stop) => stop()).catch(() => {});
    };
  });

  // Once the user stays on a page, the ones before it are thrown away.
  $effect(() => {
    void tabsStore.activeTab?.id;
    const timer = setTimeout(collectGarbage, LEFT_PAGES_MS);
    return () => clearTimeout(timer);
  });

  // General automatic periodic memory cleanup (runs silently in background; even faster in Eco Mode).
  $effect(() => {
    const baseMins = appState.autoMemoryCleanMinutes;
    if (baseMins <= 0) return;
    const effectiveMins = appState.ecoMode ? Math.min(baseMins, 3) : baseMins;
    const intervalMs = effectiveMins * 60_000;
    const id = setInterval(() => {
      runMemoryCleanup();
    }, intervalMs);
    return () => clearInterval(id);
  });

  const mediaTitle = $derived(spotifyStore.playback?.track?.name ?? null);
  const mediaArtist = $derived(
    spotifyStore.playback?.track ? spotifyStore.playback.track.artists.join(", ") : null
  );
  const mediaAlbum = $derived(spotifyStore.playback?.track?.albumName ?? null);
  const mediaCover = $derived(spotifyStore.playback?.track?.albumImageUrl ?? null);
  const mediaDuration = $derived(spotifyStore.playback?.track?.durationMs ?? null);
  const mediaPlaying = $derived(Boolean(spotifyStore.playback?.isPlaying));

  // Sync active track & playback status to Windows SMTC / macOS Now Playing / Linux MPRIS
  // only when primitive metadata or play/pause state actually changes.
  $effect(() => {
    const _rpc = discordRpcEnabled;
    void _rpc;
    const pos = untrack(() => spotifyStore.playback?.progressMs ?? null);
    void syncOsMedia({
      title: mediaTitle,
      artist: mediaArtist,
      album: mediaAlbum,
      coverUrl: mediaCover,
      positionMs: pos,
      durationMs: mediaDuration,
      isPlaying: mediaPlaying,
    });
  });

  // Eco-aware playback polling: conservative intervals to avoid Spotify API rate limits.
  $effect(() => {
    if (!spotifyStore.isAuthenticated) return;
    const intervalMs = appState.ecoMode ? 45000 : 12000;
    const id = setInterval(() => {
      if (!document.hidden) {
        void spotifyStore.refreshPlayback();
      }
    }, intervalMs);
    return () => clearInterval(id);
  });

  // The bell shows what is new without being opened. A failed try is repeated sooner.
  $effect(() => {
    if (!spotifyStore.isAuthenticated || !engineRunning) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const look = async () => {
      await notificationsStore.load();
      if (stopped) return;
      timer = setTimeout(look, notificationsStore.error ? 2 * 60_000 : 10 * 60_000);
    };
    timer = setTimeout(look, 3000);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });

  function switchMiniPlayer() {
    void toggleMiniPlayer().catch((err) => {
      spotifyStore.showToast(t("Mini oynatıcı açılamadı: {0}", errorMessage(err)));
    });
  }

  function likeCurrentSong() {
    const track = spotifyStore.playback?.track;
    if (track?.uri.startsWith("spotify:track:")) void spotifyStore.toggleLikeTrack(track);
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
    like: likeCurrentSong,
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
        if (!playlistModalOpen && !appState.linkModal) appState.toggleCommandPalette();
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
        tabsStore.toggleLyricsMain();
        break;
      case "panel":
        tabsStore.toggleSplit();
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

  onMount(() => {
    appState.applyUiScale();
    const unfollowRequests = songRequestsStore.follow();
    const unfollowGames = followGames({
      get: () => (spotifyStore.muted ? 0 : spotifyStore.lastVolume),
      set: (volume) => void spotifyStore.changeVolume(volume),
    });
    notificationsStore.watchedLists = () =>
      spotifyStore.playlists
        .map((p) => ({ id: p.id, name: p.name, owned: isOwnedPlaylist(p.ownerName), shared: p.collaborative }))
        .filter((p) => p.owned || p.shared)
        .map(({ id, name, owned }) => ({ id, name, owned }));
    void getSystemHealth().then((res) => {
      health = res;
      ecoTrayEnabled = res.ecoTrayEnabled;
      onBattery = res.onBattery;
    });
    void getDiscordRpcEnabled().then((enabled) => {
      discordRpcEnabled = enabled;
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
    let unlistenMedia: (() => void) | null = null;

    void listenPowerChanges((power) => {
      onBattery = power.onBattery;
    }).then((fn) => {
      if (disposed) fn();
      else unlistenPower = fn;
    });

    void listenMediaKeys(({ action }) => {
      if (!spotifyStore.isAuthenticated) return;
      if (action === "volume_up" || action === "volume_down") {
        void spotifyStore.nudgeVolume(action === "volume_up" ? 5 : -5);
        return;
      }
      if (action.startsWith("volume:")) {
        void spotifyStore.changeVolume(Number(action.slice(7)));
        return;
      }
      if (action.startsWith("volume_by:")) {
        void spotifyStore.nudgeVolume(Number(action.slice(10)));
        return;
      }
      if (action === "mute") {
        void spotifyStore.toggleMute();
        return;
      }
      if (action === "like") {
        likeCurrentSong();
        return;
      }
      if (action.startsWith("open:")) {
        void spotifyStore.playLink(action.slice(5));
        return;
      }
      // Rust already executes local engine media actions; only handle remote Connect actions here.
      if (spotifyStore.playback?.device?.id === "local-spox") return;
      if (action === "play") {
        void spotifyStore.playExplicit();
      } else if (action === "pause") {
        void spotifyStore.pauseExplicit();
      } else if (action === "toggle") {
        void spotifyStore.togglePlayPause();
      } else if (action === "next") {
        void spotifyStore.next();
      } else if (action === "previous") {
        void spotifyStore.previous();
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlistenMedia = fn;
    });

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
      if (e.key === "Escape" && (devicesPanelOpen || sleepPanelOpen)) {
        devicesPanelOpen = false;
        sleepPanelOpen = false;
        return;
      }
      const target = e.target as HTMLElement | null;
      const isTyping =
        target?.tagName === "INPUT" || target?.tagName === "TEXTAREA" || target?.isContentEditable;
      const modalOpen =
        appState.commandPaletteOpen ||
        playlistModalOpen ||
        appState.releaseNotesOpen ||
        Boolean(appState.linkModal || appState.soloistSetup || appState.playlistCare);
      const shortcut = shortcutFor(e, {
        fullscreen: fullscreenPlayerOpen,
        busy: Boolean(isTyping || modalOpen),
      });
      // Those of the full screen player are its own.
      if (!shortcut || shortcut.startsWith("fs")) return;
      if (shortcut === "playPause" && (devicesPanelOpen || sleepPanelOpen)) return;
      e.preventDefault();
      runShortcut(shortcut);
    };
    window.addEventListener("keydown", onKeyDown);

    // A Spotify link pasted anywhere outside a text field opens right away.
    const onPaste = (e: ClipboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest?.("input, textarea, [contenteditable='true']")) return;
      if (appState.commandPaletteOpen || playlistModalOpen || appState.linkModal || appState.soloistSetup || appState.playlistCare) return;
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
      unlistenMedia?.();
    };
  });

  async function handleToggleEcoTray() {
    const next = !ecoTrayEnabled;
    ecoTrayEnabled = next;
    await setEcoTrayEnabled(next);
  }

  async function handleToggleDiscordRpc() {
    const next = !discordRpcEnabled;
    discordRpcEnabled = next;
    await setDiscordRpcEnabled(next);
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

  function openCreatePlaylistModal() {
    playlistModalMode = "create";
    editingPlaylistId = null;
    editingInitialName = "";
    editingInitialDesc = "";
    editingInitialCover = null;
    playlistModalOpen = true;
  }

  function openEditPlaylistModal(
    pid: string,
    name: string,
    description: string,
    coverUrl: string | null = null
  ) {
    playlistModalMode = "edit";
    editingPlaylistId = pid;
    editingInitialName = name;
    editingInitialDesc = description;
    editingInitialCover = coverUrl;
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
      const created = await spotifyStore.createUserPlaylist(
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
      await spotifyStore.editUserPlaylist(
        editingPlaylistId,
        data.name,
        data.description,
        data.isPublic
      );
      tabsStore.renamePlaylistTab(editingPlaylistId, data.name);
    }
    if (targetId && data.cover !== undefined) {
      try {
        await spotifyStore.setPlaylistCover(targetId, data.cover);
      } catch (err) {
        throw new Error(t("Liste kaydedildi, kapak değişmedi: {0}", errorMessage(err)));
      }
    }
  }

  let coverInputEl = $state<HTMLInputElement | null>(null);
  let coverTargetId: string | null = null;
  let coverBusyId = $state<string | null>(null);

  function pickPlaylistCover(playlistId: string) {
    if (coverBusyId) return;
    coverTargetId = playlistId;
    coverInputEl?.click();
  }

  async function handleCoverPicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    const playlistId = coverTargetId;
    // Picking the same file again must fire the event again.
    input.value = "";
    if (!file || !playlistId) return;
    coverBusyId = playlistId;
    try {
      await spotifyStore.setPlaylistCover(playlistId, await toCoverImage(file));
    } catch (err) {
      spotifyStore.showToast(t("Kapak değişmedi: {0}", errorMessage(err)));
    } finally {
      coverBusyId = null;
    }
  }

  async function handleCheckForUpdate() {
    if (checkingUpdate || installingUpdate) return;
    checkingUpdate = true;
    try {
      const info = await checkForUpdate();
      availableUpdate = info;
      updateDismissed = false;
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

  async function handleFixCustomClientIdSession() {
    await spotifyStore.logout();
    await spotifyStore.login();
  }

  function startSidebarResize(e: MouseEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startW = appState.sidebarWidth;
    const onMove = (ev: MouseEvent) => appState.setSidebarWidth(startW + (ev.clientX - startX));
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  function startSplitResize(e: MouseEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startW = appState.splitWidth;
    const onMove = (ev: MouseEvent) => appState.setSplitWidth(startW - (ev.clientX - startX));
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  function formatTotalDuration(tracks: { durationMs: number }[]): string {
    const totalMins = Math.round(tracks.reduce((acc, t) => acc + t.durationMs, 0) / 60000);
    if (totalMins <= 0) return "";
    if (totalMins < 60) return t("{0} dk", totalMins);
    const hrs = Math.floor(totalMins / 60);
    const mins = totalMins % 60;
    return t("{0} sa {1} dk", hrs, mins);
  }

  function playContext(contextUri: string | undefined, shuffled: boolean) {
    return spotifyStore.playContext(contextUri, shuffled);
  }

  function ownerLabel(ownerName?: string): string {
    const name = ownerName === spotifyStore.user?.id ? spotifyStore.user?.displayName : ownerName;
    return name && !/^[a-z0-9]{20,}$/i.test(name) ? name : "";
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  function formatTime(ms: number): string {
    const total = Math.max(0, Math.floor(ms / 1000));
    const min = Math.floor(total / 60);
    const sec = total % 60;
    return `${min}:${sec.toString().padStart(2, "0")}`;
  }

  function navIcon(kind: string): IconName {
    if (kind === "home") return "home";
    if (kind === "library") return "disc";
    if (kind === "liked") return "heart";
    if (kind === "downloads") return "download";
    if (kind === "activity") return "activity";
    if (kind === "smart" || kind === "recap") return "waves";
    if (kind === "profile") return "user";
    if (kind === "search") return "search";
    if (kind === "podcasts") return "podcast";
    if (kind === "settings") return "settings";
    return "music";
  }
</script>

<svelte:window ondragover={refuseFiles} ondrop={refuseFiles} />

<GlassLight tint={appState.coverTint} />

<div
  class="{fullscreenPlayerOpen
    ? 'hidden'
    : 'flex'} spox-clear h-screen w-screen flex-col overflow-hidden bg-[#111214] text-[#eceef2] {appState.calm
    ? 'eco-mode'
    : ''}"
>
  <TabBar update={availableUpdate} onInstallUpdate={() => void handleInstallUpdate()} />

  {#if appState.playerPosition === "top"}
    {@render playerBar()}
  {/if}

  <div class="flex flex-1 overflow-hidden px-2 pb-2">
    {#if appState.layout !== "zen"}
      <aside
        style={appState.layout === "compact" ? "" : `width: ${appState.sidebarWidth}px;`}
        class="flex shrink-0 flex-col rounded-2xl bg-[#16171b] p-2.5 {appState.layout === 'compact'
          ? 'w-[68px] items-center'
          : ''}"
      >
        <!-- In a low window the pages scroll, so that the playlists keep some room. -->
        <nav
          class="flex w-full flex-col gap-0.5 {appState.layout === 'compact'
            ? 'no-scrollbar min-h-0 overflow-x-hidden overflow-y-auto'
            : 'shrink-0'}"
        >
          {#each [
            { id: "home", title: t("Ana Sayfa"), kind: "home" as const },
            { id: "library", title: t("Kitaplığın"), kind: "library" as const },
            { id: "liked", title: t("Beğenilenler"), kind: "liked" as const },
            { id: "search", title: t("Keşfet & Ara"), kind: "search" as const },
          ] as item (item.id)}
            {@const active = tabsStore.activeTabId === item.id}
            <button
              type="button"
              onclick={() => tabsStore.openTab({ id: item.id, title: item.title, kind: item.kind })}
              class="flex items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left text-[12.5px] transition-colors {active
                ? 'bg-white/[0.08] text-[#eceef2]'
                : 'text-[#8e939f] hover:bg-white/[0.04] hover:text-[#d5d8e0]'} {appState.layout === 'compact'
                ? 'justify-center px-0'
                : ''}"
              title={item.title}
            >
              <Icon name={navIcon(item.kind)} size={15} class="shrink-0" />
              {#if appState.layout !== "compact"}
                <span class="truncate">{item.title}</span>
              {/if}
            </button>
          {/each}

          {#if appState.layout !== "compact"}
            <div class="mt-1 grid grid-cols-4 gap-1 rounded-xl bg-white/[0.025] p-1">
              {#each [
                { id: "downloads", title: t("İndirilenler"), kind: "downloads" as const },
                { id: "activity", title: t("Etkinlik"), kind: "activity" as const },
                { id: "podcasts", title: t("Podcastler"), kind: "podcasts" as const },
                { id: "settings", title: t("Ayarlar"), kind: "settings" as const },
              ] as item (item.id)}
                {@const active = tabsStore.activeTabId === item.id}
                <button
                  type="button"
                  onclick={() => tabsStore.openTab({ id: item.id, title: item.title, kind: item.kind })}
                  class="flex h-7 items-center justify-center rounded-lg transition-colors {active
                    ? 'bg-white/[0.1] text-[#eceef2]'
                    : 'text-[#838894] hover:bg-white/[0.05] hover:text-[#d5d8e0]'}"
                  title={item.title}
                  aria-label={item.title}
                >
                  <Icon name={navIcon(item.kind)} size={14} />
                </button>
              {/each}
            </div>
          {:else}
            {#each [
              { id: "downloads", title: t("İndirilenler"), kind: "downloads" as const },
              { id: "activity", title: t("Etkinlik"), kind: "activity" as const },
              { id: "podcasts", title: t("Podcastler"), kind: "podcasts" as const },
            ] as item (item.id)}
              {@const active = tabsStore.activeTabId === item.id}
              <button
                type="button"
                onclick={() => tabsStore.openTab({ id: item.id, title: item.title, kind: item.kind })}
                class="flex items-center justify-center rounded-xl px-0 py-1.5 transition-colors {active
                  ? 'bg-white/[0.08] text-[#eceef2]'
                  : 'text-[#8e939f] hover:bg-white/[0.04] hover:text-[#d5d8e0]'}"
                title={item.title}
              >
                <Icon name={navIcon(item.kind)} size={15} class="shrink-0" />
              </button>
            {/each}
          {/if}
        </nav>

        {#if spotifyStore.isAuthenticated}
          <!-- Made anew, so that the rows do not stretch from one width to the other. -->
          {#key appState.layout === "compact"}
            <SidebarPlaylists compact={appState.layout === "compact"} onCreatePlaylist={openCreatePlaylistModal} />
          {/key}
        {/if}

        {#if spotifyStore.isAuthenticated && appState.layout === "compact"}
          <button
            type="button"
            onclick={() => appState.setLayout("classic")}
            class="mt-2 flex h-8 w-10 shrink-0 items-center justify-center rounded-xl bg-[#111214] text-[#8e939f] transition-colors hover:bg-[#22242a] hover:text-[#eceef2]"
            title={t("Klasik kenar çubuğuna genişlet")}
            aria-label={t("Klasik kenar çubuğuna genişlet")}
          >
            <Icon name="chevron-right" size={14} />
          </button>
        {/if}

        {#if appState.layout !== "compact"}
          <div class="mt-auto shrink-0 pt-2">
            <div class="grid grid-cols-3 gap-0.5 rounded-xl bg-[#111214] p-0.5">
              {#each layouts as item (item.id)}
                <button
                  type="button"
                  onclick={() => appState.setLayout(item.id)}
                  class="rounded-lg py-1 text-[11px] transition-colors {appState.layout === item.id
                    ? 'bg-[#22242a] text-[#eceef2]'
                    : 'text-[#777c88] hover:text-[#c5c9d2]'}"
                >
                  {item.label}
                </button>
              {/each}
            </div>
          </div>
        {/if}
      </aside>

      {#if appState.layout !== "compact"}
        <button
          type="button"
          onmousedown={startSidebarResize}
          class="w-2 shrink-0 cursor-col-resize bg-transparent transition-colors hover:bg-white/[0.06]"
          title={t("Kenar çubuğunu boyutlandır")}
          aria-label={t("Kenar çubuğunu boyutlandır")}
        ></button>
      {:else}
        <div class="w-2 shrink-0"></div>
      {/if}
    {/if}

    <main class="flex min-w-0 flex-1 overflow-hidden">
      <section
        class="spox-page flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl bg-[#191b1f] px-7 py-6"
        style={mainAmbientStyle}
      >
        {#if isOffline}
          <div class="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl bg-amber-500/10 px-3.5 py-2 text-xs text-amber-200 ring-1 ring-amber-400/20">
            <span>{t("Çevrimdışı mod — indirilen çalma listelerin ve parçaların görüntülenebilir.")}</span>
            <button
              type="button"
              onclick={() => tabsStore.openTab({ id: "downloads", title: t("İndirilenler"), kind: "downloads" })}
              class="shrink-0 rounded-lg bg-amber-400/20 px-2.5 py-1 text-[11px] font-medium text-amber-100 transition-colors hover:bg-amber-400/30"
            >
              {t("İndirilenleri Aç")}
            </button>
          </div>
        {/if}

        {#if !isOffline}
          <ConnectionBanner />
        {/if}

        {#if availableUpdate && !updateDismissed}
          <div class="mb-4 flex items-center justify-between gap-3 rounded-xl bg-[#22262b] px-3.5 py-2.5 text-xs text-[#eceef2] ring-1 ring-white/[0.08]">
            <span>
              {t("Yeni Spox sürümü hazır:")} <strong class="font-medium">v{availableUpdate.version}</strong>
            </span>
            <div class="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                disabled={installingUpdate}
                onclick={handleInstallUpdate}
                class="rounded-lg bg-[#eceef2] px-3 py-1 text-[11px] font-medium text-[#111214] transition-colors hover:bg-white disabled:opacity-50"
              >
                {installingUpdate ? t("İndiriliyor...") : t("Şimdi Güncelle")}
              </button>
              <button
                type="button"
                disabled={installingUpdate}
                onclick={() => (updateDismissed = true)}
                class="flex h-6 w-6 items-center justify-center rounded-lg text-[#878c98] hover:bg-white/10 hover:text-white"
                aria-label={t("Kapat")}
              >
                <Icon name="close" size={12} />
              </button>
            </div>
          </div>
        {/if}

        {#if spotifyStore.isAuthenticated && spotifyStore.authStatus?.usingCustomClientId}
          <div class="mb-4 flex items-center justify-between gap-3 rounded-xl bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200 ring-1 ring-amber-400/20">
            <span>
              {t("Özel geliştirici Client ID ile giriş yapıldığı için yerel ses motoru parça çalamıyor. Varsayılan girişe geçmek için tıkla:")}
            </span>
            <button
              type="button"
              onclick={handleFixCustomClientIdSession}
              class="shrink-0 rounded-lg bg-[#eceef2] px-3 py-1 text-[11px] font-medium text-[#111214] hover:bg-white"
            >
              {t("Tek Tıkla Düzelt")}
            </button>
          </div>
        {/if}

        {#if spotifyStore.isAuthenticated && spotifyStore.errorMessage}
          <div class="mb-4 flex items-center justify-between gap-3 rounded-xl bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200 ring-1 ring-amber-400/20">
            <span>{spotifyStore.errorMessage.replace(/^Error: /, "")}</span>
            <div class="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                onclick={() => {
                  if (spotifyStore.errorMessage !== spotifyStore.engineHelp) {
                    void spotifyStore.loadAuthenticatedData(true);
                    return;
                  }
                  spotifyStore.errorMessage = null;
                  if (spotifyStore.soloist?.supported) {
                    appState.soloistSetup = spotifyStore.soloistExpired ? "update" : "setup";
                  } else {
                    tabsStore.openTab({ id: "settings", title: t("Ayarlar"), kind: "settings" });
                  }
                }}
                class="shrink-0 rounded-lg bg-white/10 px-2.5 py-1 text-[11px] text-white hover:bg-white/15"
              >
                {spotifyStore.errorMessage === spotifyStore.engineHelp ? t("Motoru Kur") : t("Tekrar Dene")}
              </button>
              <button
                type="button"
                onclick={() => (spotifyStore.errorMessage = null)}
                class="flex h-6 w-6 items-center justify-center rounded-lg text-amber-200/70 hover:bg-white/10 hover:text-white"
                aria-label={t("Kapat")}
              >
                <Icon name="close" size={12} />
              </button>
            </div>
          </div>
        {/if}

        {#if spotifyStore.bootstrapping}
          <div class="flex flex-1 items-center justify-center text-xs text-[#757a86]">
            {t("Yükleniyor...")}
          </div>
        {:else if !spotifyStore.isAuthenticated && tabsStore.activeTab?.kind !== "settings"}
          <LoginView />
        {:else}
          {#key tabsStore.activeTabId}
          <div class="spox-view-enter flex min-h-0 flex-1 flex-col">
        {#if tabsStore.activeTab?.kind === "liked"}
          <div class="relative mb-5 flex min-h-24 shrink-0 items-end justify-between">
            <PlaylistBackdrop tracks={spotifyStore.likedTracks} />
            <div class="relative">
              <h1 class="text-2xl font-bold tracking-tight text-[#eceef2]">{t("Beğenilen Şarkılar")}</h1>
              <p class="mt-0.5 text-xs text-[#7d828e]">
                {spotifyStore.likedTotal > spotifyStore.likedTracks.length
                  ? t("{0} / {1} parça", spotifyStore.likedTracks.length, spotifyStore.likedTotal)
                  : t("{0} parça", spotifyStore.likedTracks.length)}
              </p>
            </div>
            <button
              type="button"
              onclick={() => spotifyStore.loadLikedTracks(true)}
              class="relative inline-flex items-center gap-1.5 rounded-xl bg-[#202228] px-3 py-1.5 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white"
            >
              <Icon name="refresh" size={13} />
              <span>{t("Yenile")}</span>
            </button>
          </div>
          {#key "liked-main"}
            <TrackList
              tracks={spotifyStore.likedTracks}
              contextUri={likedContextUri}
              showFilter={true}
              hasMore={spotifyStore.likedHasMore}
              loadingMore={spotifyStore.likedLoadingMore}
              onLoadMore={() => void spotifyStore.loadMoreLikedTracks()}
              emptyText={spotifyStore.likedLoadingMore || !spotifyStore.likedLoaded
                ? t("Beğenilen şarkılar yükleniyor...")
                : t("Beğenilen şarkı bulunamadı.")}
              errorText={spotifyStore.likedError}
              onRetry={() => void spotifyStore.loadLikedTracks(true)}
            />
          {/key}
        {:else if tabsStore.activeTab?.kind === "playlist" && tabsStore.activeTab.playlistId}
          {@const pid = tabsStore.activeTab.playlistId}
          {@const plSummary = spotifyStore.playlists.find((p) => p.id === pid)}
          {@const plTracks = spotifyStore.playlistTracks[pid] ?? []}
          {@const plMeta = spotifyStore.playlistMeta[pid]}
          {@const plLoaded = Boolean(spotifyStore.playlistTracks[pid])}
          {@const canEditPl = isOwnedPlaylist(plSummary?.ownerName ?? tabsStore.activeTab.subtitle)}
          {@const durationLabel = formatTotalDuration(plTracks)}
          {@const dlCount = spotifyStore.getPlaylistDownloadedCount(pid)}
          {@const allDl = spotifyStore.isPlaylistFullyDownloaded(pid)}
          {@const downloadingPl = Boolean(spotifyStore.downloadingLists[pid])}
          {@const plCoverUrl = plSummary?.imageUrl ?? tabsStore.activeTab.imageUrl ?? null}
          {@const plMosaicUrls = plSummary?.mosaicUrls?.length
            ? plSummary.mosaicUrls
            : tabsStore.activeTab.mosaicUrls?.length
              ? tabsStore.activeTab.mosaicUrls
              : !plCoverUrl
                ? Array.from(
                    new Set(
                      plTracks
                        .map((t) => t.albumImageUrl)
                        .filter((u): u is string => Boolean(u))
                    )
                  ).slice(0, 4)
                : []}
          {@const plPlaying = spotifyStore.isFrom(tabsStore.activeTab.playlistUri) && Boolean(spotifyStore.playback?.isPlaying)}
          <div class="relative mb-5 flex shrink-0 flex-wrap items-end gap-5">
            <PlaylistBackdrop coverUrl={plCoverUrl ?? plMosaicUrls[0]} tracks={plTracks} />
            <div class="group relative h-32 w-32 shrink-0 max-lg:h-20 max-lg:w-20">
              <PlaylistCover
                imageUrl={plCoverUrl}
                mosaicUrls={plMosaicUrls}
                alt={tabsStore.activeTab.title}
                sizeClass="h-32 w-32 max-lg:h-20 max-lg:w-20 shadow-xl"
                roundedClass="rounded-2xl"
                iconSize={30}
              />
              {#if canEditPl}
                <button
                  type="button"
                  disabled={coverBusyId !== null}
                  onclick={() => pickPlaylistCover(pid)}
                  class="spox-cover-edit absolute inset-0 flex items-center justify-center rounded-2xl text-xs font-medium transition-opacity focus-visible:opacity-100 group-hover:opacity-100 {coverBusyId ===
                  pid
                    ? 'opacity-100'
                    : 'opacity-0'}"
                  aria-label={t("Kapak fotoğrafını değiştir")}
                >
                  {coverBusyId === pid ? t("Yükleniyor...") : t("Fotoğraf Seç")}
                </button>
              {/if}
            </div>

            <div class="relative min-w-0 flex-1">
              <div class="flex items-center gap-2 text-[11px] font-medium uppercase tracking-wider text-[#b7bcc6]">
                <span>{t("Çalma Listesi")}</span>
                {#if plSummary?.collaborative}
                  <span class="text-[#5eead4]">{t("• Ortak")}</span>
                {/if}
                {#if allDl}
                  <span class="text-[#5eead4]">{t("• İndirildi")}</span>
                {/if}
              </div>
              <h1 class="mt-0.5 truncate text-3xl font-bold tracking-tight text-[#eceef2]">
                {tabsStore.activeTab.title}
              </h1>
              {#if plSummary?.description}
                <p class="mt-1 line-clamp-1 text-xs text-[#878c98]">{plSummary.description}</p>
              {/if}
              <PlaylistPeople
                playlistId={pid}
                ownerText={ownerLabel(tabsStore.activeTab.subtitle)}
                details={[
                  plMeta?.total || plTracks.length ? t("{0} parça", plMeta?.total || plTracks.length) : "",
                  durationLabel,
                ]
                  .filter(Boolean)
                  .join(" • ")}
                version={plTracks}
              />

              <div class="mt-3 flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onclick={() => void spotifyStore.playOrPauseContext(tabsStore.activeTab?.playlistUri)}
                  class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-[#eceef2] px-3.5 text-xs font-semibold text-[#111214] transition-colors hover:bg-white active:scale-95"
                  title={plPlaying ? t("Duraklat") : t("Oynat")}
                  aria-label={plPlaying ? t("Duraklat") : t("Listeyi oynat")}
                >
                  <Icon name={plPlaying ? "pause" : "play"} size={12} />
                  <span>{plPlaying ? t("Duraklat") : t("Oynat")}</span>
                </button>

                <button
                  type="button"
                  onclick={() => {
                    const plUri = tabsStore.activeTab?.playlistUri;
                    if (plUri && spotifyStore.lastContextUri === plUri && spotifyStore.playback?.track) {
                      void spotifyStore.toggleShuffle();
                    } else {
                      void playContext(plUri, true);
                    }
                  }}
                  class="relative flex h-9 w-9 items-center justify-center rounded-full transition-colors hover:bg-white/[0.06] active:scale-95 {spotifyStore.shuffle
                    ? 'text-[#38d9e8]'
                    : 'text-[#989da8] hover:text-white'}"
                  title={spotifyStore.shuffle ? t("Karışık çalma açık") : t("Karıştırarak oynat")}
                  aria-label={t("Karıştırarak oynat")}
                >
                  <Icon name="shuffle" size={17} />
                  {#if spotifyStore.shuffle}
                    <span class="absolute bottom-1 h-1 w-1 rounded-full bg-[#38d9e8]"></span>
                  {/if}
                </button>

                <button
                  type="button"
                  onclick={() => {
                    if (downloadingPl) {
                      spotifyStore.stopDownloads();
                      return;
                    }
                    void spotifyStore.downloadTrackList(spotifyStore.playlistTracks[pid] ?? [], {
                      id: pid,
                      uri: tabsStore.activeTab?.playlistUri ?? `spotify:playlist:${pid}`,
                      name: plSummary?.name || tabsStore.activeTab?.title || t("Çalma Listesi"),
                      ownerName: plSummary?.ownerName ?? tabsStore.activeTab?.subtitle ?? "",
                      imageUrl: plCoverUrl,
                      mosaicUrls: plMosaicUrls,
                    });
                  }}
                  class="flex h-9 w-9 items-center justify-center rounded-full transition-colors hover:bg-white/[0.06] active:scale-95 {allDl || downloadingPl
                    ? 'text-[#5eead4]'
                    : 'text-[#989da8] hover:text-white'}"
                  title={downloadingPl
                    ? t("İndirmeyi durdur")
                    : allDl
                      ? t("İndirildi ({0} parça)", dlCount)
                      : dlCount > 0
                        ? t("Eksikleri indir ({0}/{1} indirildi)", dlCount, plMeta?.total ?? plTracks.length)
                        : t("Tümünü çevrimdışı önbelleğe indir")}
                  aria-label={downloadingPl ? t("İndirmeyi durdur") : t("Listeyi indir")}
                >
                  {#if downloadingPl}
                    <span class="flex h-[20px] w-[20px] items-center justify-center rounded-full border-[1.75px] border-[#5eead4]">
                      <span class="h-[7px] w-[7px] rounded-[1.5px] bg-[#5eead4]"></span>
                    </span>
                  {:else if allDl}
                    <span class="flex h-[20px] w-[20px] items-center justify-center rounded-full border-[1.75px] border-[#5eead4]">
                      <Icon name="check" size={11} />
                    </span>
                  {:else}
                    <Icon name="download" size={17} />
                  {/if}
                </button>

                {#if !canEditPl}
                  {@const inLib = spotifyStore.playlists.some((p) => p.id === pid)}
                  <button
                    type="button"
                    onclick={() => void handleTogglePlaylistInLibrary(pid, inLib)}
                    class="flex h-9 w-9 items-center justify-center rounded-full transition-colors hover:bg-white/[0.06] active:scale-95 {inLib
                      ? 'text-[#5eead4] hover:text-red-300'
                      : 'text-[#989da8] hover:text-white'}"
                    title={inLib ? t("Kitaplıktan kaldır") : t("Kitaplığa ekle")}
                    aria-label={inLib ? t("Kitaplıktan kaldır") : t("Kitaplığa ekle")}
                  >
                    <Icon name={inLib ? "check" : "plus"} size={17} />
                  </button>
                {/if}

                <div class="relative">
                  <button
                    type="button"
                    onclick={() => (playlistMenuOpen = !playlistMenuOpen)}
                    class="flex h-9 w-9 items-center justify-center rounded-full text-[#989da8] transition-colors hover:bg-white/[0.06] hover:text-white active:scale-95"
                    title={t("Diğer seçenekler")}
                    aria-label={t("Diğer seçenekler")}
                  >
                    <Icon name="more" size={17} />
                  </button>

                  {#if playlistMenuOpen}
                    <div
                      class="fixed inset-0 z-40"
                      role="presentation"
                      onclick={() => (playlistMenuOpen = false)}
                    ></div>
                    <div
                      class="absolute top-10 left-0 z-50 w-52 rounded-2xl bg-[#1e2026] p-1.5 text-[12.5px] shadow-[0_18px_48px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
                      role="menu"
                    >
                      {#if canEditPl}
                        <button
                          type="button"
                          onclick={() => {
                            playlistMenuOpen = false;
                            openEditPlaylistModal(
                              pid,
                              plSummary?.name || tabsStore.activeTab?.title || "",
                              plSummary?.description ?? "",
                              plSummary?.imageUrl ?? null
                            );
                          }}
                          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] hover:bg-white/[0.07] hover:text-white"
                        >
                          <Icon name="settings" size={13} />
                          <span>{t("Düzenle / Gizlilik")}</span>
                        </button>

                        <button
                          type="button"
                          onclick={() => {
                            playlistMenuOpen = false;
                            pickPlaylistCover(pid);
                          }}
                          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] hover:bg-white/[0.07] hover:text-white"
                        >
                          <Icon name="image" size={13} />
                          <span>{t("Kapak Fotoğrafı Seç")}</span>
                        </button>

                        <button
                          type="button"
                          onclick={async () => {
                            playlistMenuOpen = false;
                            if (!plSummary?.collaborative) {
                              await spotifyStore.togglePlaylistCollaborative(pid, true);
                            }
                            await spotifyStore.copyShareLink(
                              `https://open.spotify.com/playlist/${pid}`,
                              t("Katkı davet")
                            );
                          }}
                          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] hover:bg-white/[0.07] hover:text-white"
                        >
                          <Icon name="users" size={13} />
                          <span>{t("Katkıya Davet Et")}</span>
                        </button>

                        {#if plSummary?.collaborative}
                          <button
                            type="button"
                            onclick={() => {
                              playlistMenuOpen = false;
                              void spotifyStore.togglePlaylistCollaborative(pid, false);
                            }}
                            class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-amber-300 hover:bg-white/[0.07]"
                          >
                            <Icon name="close" size={13} />
                            <span>{t("Ortak Listeyi Kapat")}</span>
                          </button>
                        {/if}
                      {/if}

                      <button
                        type="button"
                        onclick={() => {
                          playlistMenuOpen = false;
                          void spotifyStore.enqueuePlaylist(pid, `spotify:playlist:${pid}`);
                        }}
                        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] hover:bg-white/[0.07] hover:text-white"
                      >
                        <Icon name="queue" size={13} />
                        <span>{t("Sıraya Ekle")}</span>
                      </button>

                      <button
                        type="button"
                        onclick={() => {
                          playlistMenuOpen = false;
                          const pinnedNow = appState.togglePinPlaylist(pid);
                          spotifyStore.showToast(
                            pinnedNow ? t("Liste üstte sabitlendi") : t("Sabitleme kaldırıldı")
                          );
                        }}
                        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] hover:bg-white/[0.07] hover:text-white"
                      >
                        <Icon name="pin" size={13} class={appState.isPlaylistPinned(pid) ? "text-[#5eead4]" : ""} />
                        <span>{appState.isPlaylistPinned(pid) ? t("Sabitlemeyi Kaldır") : t("Listeyi Sabitle")}</span>
                      </button>

                      <button
                        type="button"
                        onclick={() => {
                          playlistMenuOpen = false;
                          void spotifyStore.copyShareLink(
                            `https://open.spotify.com/playlist/${pid}`,
                            t("Çalma listesi")
                          );
                        }}
                        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] hover:bg-white/[0.07] hover:text-white"
                      >
                        <Icon name="link" size={13} />
                        <span>{t("Bağlantıyı Paylaş")}</span>
                      </button>

                      <button
                        type="button"
                        onclick={() => {
                          playlistMenuOpen = false;
                          void spotifyStore.loadPlaylistTracks(pid, true);
                        }}
                        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] hover:bg-white/[0.07] hover:text-white"
                      >
                        <Icon name="refresh" size={13} />
                        <span>{t("Listeyi Yenile")}</span>
                      </button>

                      {#each CARE_PAGES.slice(0, canEditPl ? 2 : 1) as page (page)}
                        <button
                          type="button"
                          onclick={() => {
                            playlistMenuOpen = false;
                            appState.playlistCare = {
                              id: pid,
                              name: plSummary?.name || tabsStore.activeTab?.title || "",
                              canEdit: canEditPl,
                              page,
                            };
                          }}
                          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] hover:bg-white/[0.07] hover:text-white"
                        >
                          <Icon name={page === "copies" ? "copy" : "leaf"} size={13} />
                          <span>{page === "copies" ? t("Yedekle ve Dışa Aktar") : t("Listeyi Temizle")}</span>
                        </button>
                      {/each}

                      <div class="my-1 h-px bg-white/[0.06]"></div>

                      <button
                        type="button"
                        onclick={() => {
                          const inLib = Boolean(spotifyStore.playlists.some((p) => p.id === pid));
                          void handleTogglePlaylistInLibrary(pid, inLib);
                          if (!inLib || confirmRemovePlaylistId === null) {
                            playlistMenuOpen = false;
                          }
                        }}
                        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left transition-colors {confirmRemovePlaylistId === pid
                          ? 'bg-red-500/20 text-red-200'
                          : 'text-red-300 hover:bg-red-500/12'}"
                      >
                        <Icon name="close" size={13} />
                        <span>
                          {spotifyStore.playlists.some((p) => p.id === pid)
                            ? confirmRemovePlaylistId === pid
                              ? t("Silmeyi Onayla")
                              : isOwnedPlaylist(plSummary?.ownerName)
                                ? t("Listeyi Sil")
                                : t("Kitaplıktan Kaldır")
                            : t("Kitaplığa Ekle")}
                        </span>
                      </button>
                    </div>
                  {/if}
                </div>
              </div>
            </div>
          </div>
          {#key pid}
            <TrackList
              tracks={plTracks}
              contextUri={tabsStore.activeTab.playlistUri}
              playlistId={canEditPl || plSummary?.collaborative ? pid : undefined}
              showFilter={true}
              hasMore={Boolean(plMeta?.hasMore)}
              loadingMore={Boolean(plMeta?.loadingMore)}
              onLoadMore={() => void spotifyStore.loadMorePlaylistTracks(pid)}
              emptyText={plMeta?.loadingMore || !plLoaded
                ? t("Parçalar yükleniyor...")
                : t("Bu çalma listesinde henüz parça yok.")}
              errorText={spotifyStore.playlistErrors[pid]}
              onRetry={() => void spotifyStore.loadPlaylistTracks(pid, true)}
            />
          {/key}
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
          <LibraryView onCreatePlaylist={openCreatePlaylistModal} />
        {:else if tabsStore.activeTab?.kind === "lyrics"}
          <LyricsView covered={fullscreenPlayerOpen} />
        {:else if tabsStore.activeTab?.kind === "search"}
          <SearchView />
        {:else if tabsStore.activeTab?.kind === "settings"}
          <SettingsView
            {health}
            {ecoTrayEnabled}
            {discordRpcEnabled}
            {audioQualityKbps}
            {audioQualityBusy}
            {availableUpdate}
            {checkingUpdate}
            {installingUpdate}
            onToggleEcoTray={() => void handleToggleEcoTray()}
            onToggleDiscordRpc={() => void handleToggleDiscordRpc()}
            onSetAudioQuality={(kbps) => void handleSetAudioQuality(kbps)}
            onCheckForUpdate={() => void handleCheckForUpdate()}
            onInstallUpdate={() => void handleInstallUpdate()}
          />
        {:else}
          <HomeView {health} onCreatePlaylist={openCreatePlaylistModal} />
        {/if}
          </div>
          {/key}
        {/if}
      </section>

      {#if tabsStore.splitTab}
        {@const split = tabsStore.splitTab}
        <button
          type="button"
          onmousedown={startSplitResize}
          class="w-2 shrink-0 cursor-col-resize bg-transparent transition-colors hover:bg-white/[0.06]"
          title={t("Yan paneli boyutlandır")}
          aria-label={t("Yan paneli boyutlandır")}
        ></button>
        <section
          style="width: {appState.splitWidth}px;"
          class="spox-page spox-panel-enter flex min-h-0 shrink-0 flex-col overflow-hidden rounded-2xl bg-[#16171b] p-5"
        >
          <div class="mb-3.5 flex shrink-0 items-center justify-between gap-2 border-b border-white/[0.06] pb-2">
            {#if split.kind === "now-playing" || split.kind === "lyrics"}
              <div class="flex min-w-0 items-center gap-3">
                {#each [
                  { id: "info", label: t("Bilgi"), title: t("Parça Bilgisi") },
                  { id: "queue", label: t("Sıra"), title: t("Çalma Sırası") },
                  { id: "recent", label: t("Geçmiş"), title: t("Son Çalınanlar") },
                  { id: "friends", label: t("Arkadaşlar"), title: t("Arkadaş Etkinliği") },
                ] as tab (tab.id)}
                  {@const active = appState.rightPaneMode === tab.id}
                  <button
                    type="button"
                    onclick={() => (appState.rightPaneMode = tab.id as RightPaneMode)}
                    title={tab.title}
                    class="relative flex {tab.id === 'friends'
                      ? 'min-w-0'
                      : 'shrink-0'} pb-1 text-[12px] transition-colors {active
                      ? 'font-semibold text-[#eceef2]'
                      : 'font-medium text-[#7a7f8b] hover:text-[#c7cbd4]'}"
                  >
                    <span class="truncate">{tab.label}</span>
                    {#if tab.id === "queue" && songRequestsStore.list.length > 0}
                      <span
                        class="ml-1 rounded-full bg-violet-500/25 px-1.5 text-[10px] leading-4 font-semibold text-violet-200"
                        title={t("Şarkı istekleri")}
                      >
                        {songRequestsStore.list.length}
                      </span>
                    {/if}
                    {#if active}
                      <span class="absolute right-0 -bottom-[9px] left-0 h-[2px] rounded-full bg-[#38d9e8]"></span>
                    {/if}
                  </button>
                {/each}
              </div>
            {:else}
              <h2 class="truncate text-[13px] font-medium text-[#eceef2]">{split.title}</h2>
            {/if}
            <button
              type="button"
              onclick={() => tabsStore.toggleSplit()}
              class="flex h-6 w-6 items-center justify-center rounded-lg text-[#7a7f8b] hover:bg-white/[0.07] hover:text-white"
              aria-label={t("Bölünmüş paneli kapat")}
            >
              <Icon name="close" size={13} />
            </button>
          </div>

          {#if split.kind === "now-playing" || split.kind === "lyrics"}
            {#key appState.rightPaneMode}
              <div class="spox-view-enter flex min-h-0 flex-1 flex-col">
                {#if appState.rightPaneMode === "queue"}
                  <QueuePanel />
                {:else if appState.rightPaneMode === "friends"}
                  <FriendActivityPanel />
                {:else if appState.rightPaneMode === "recent"}
                  <div class="flex min-h-0 flex-1 flex-col">
                    <div class="mb-2 flex items-center justify-between">
                      <span class="text-[11px] font-medium text-[#727783]">
                        {t("Son Çalınanlar ({0})", spotifyStore.recentTracks.length)}
                      </span>
                    </div>
                    {#if spotifyStore.recentTracks.length === 0}
                      <div class="flex flex-1 items-center justify-center text-center text-xs text-[#727783]">
                        {t("Henüz çalınan parça kaydı yok.")}
                      </div>
                    {:else}
                      <div class="spox-page-scroll no-scrollbar min-h-0 flex-1 space-y-0.5 overflow-x-hidden overflow-y-auto">
                        {#each spotifyStore.recentTracks as entry (entry.track.id + ":" + entry.playedAt)}
                          {@const isCur = spotifyStore.playback?.track?.uri === entry.track.uri}
                          <button
                            type="button"
                            onclick={() =>
                              void spotifyStore.playTrack(entry.track, entry.contextUri ?? undefined)}
                            class="flex w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors hover:bg-white/[0.05]"
                          >
                            {#if !(appState.ecoMode && appState.ecoHideRowCovers)}
                              {#if entry.track.albumImageUrl}
                                <img
                                  src={cachedCoverUrl(entry.track.albumImageUrl, 32)}
                                  alt={entry.track.albumName}
                                  loading="lazy"
                                  decoding="async"
                                  class="h-8 w-8 shrink-0 rounded-lg object-cover"
                                />
                              {:else}
                                <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                                  <Icon name="music" size={12} />
                                </div>
                              {/if}
                            {/if}
                            <div class="min-w-0 flex-1">
                              <div class="truncate text-xs {isCur ? 'font-medium text-[#2ec26b]' : 'text-[#eceef2]'}">
                                {entry.track.name}
                              </div>
                              <div class="truncate text-[11px] text-[#7c818d]">
                                {entry.track.artists.join(", ")}
                              </div>
                            </div>
                          </button>
                        {/each}
                      </div>
                    {/if}
                  </div>
                {:else}
                  <NowPlayingInfoPanel />
                {/if}
              </div>
            {/key}
          {:else if split.kind === "liked"}
            {#key "liked-split"}
              <TrackList
                tracks={spotifyStore.likedTracks}
                contextUri={likedContextUri}
                compactMode={true}
                hasMore={spotifyStore.likedHasMore}
                loadingMore={spotifyStore.likedLoadingMore}
                onLoadMore={() => void spotifyStore.loadMoreLikedTracks()}
                emptyText={spotifyStore.likedLoadingMore || !spotifyStore.likedLoaded
                  ? t("Beğenilen şarkılar yükleniyor...")
                  : t("Beğenilen şarkı yok.")}
                errorText={spotifyStore.likedError}
                onRetry={() => void spotifyStore.loadLikedTracks(true)}
              />
            {/key}
          {:else if split.kind === "playlist" && split.playlistId}
            {@const spid = split.playlistId}
            {@const spMeta = spotifyStore.playlistMeta[spid]}
            {@const spSummary = spotifyStore.playlists.find((p) => p.id === spid)}
            {@const spLoaded = Boolean(spotifyStore.playlistTracks[spid])}
            {#key `split-${spid}`}
              <TrackList
                tracks={spotifyStore.playlistTracks[spid] ?? []}
                contextUri={split.playlistUri}
                playlistId={isOwnedPlaylist(spSummary?.ownerName ?? split.subtitle) || spSummary?.collaborative
                  ? spid
                  : undefined}
                compactMode={true}
                hasMore={Boolean(spMeta?.hasMore)}
                loadingMore={Boolean(spMeta?.loadingMore)}
                onLoadMore={() => void spotifyStore.loadMorePlaylistTracks(spid)}
                emptyText={spMeta?.loadingMore || !spLoaded
                  ? t("Parçalar yükleniyor...")
                  : t("Bu çalma listesinde parça yok.")}
                errorText={spotifyStore.playlistErrors[spid]}
                onRetry={() => void spotifyStore.loadPlaylistTracks(spid, true)}
              />
            {/key}
          {:else}
            <NowPlayingInfoPanel />
          {/if}
        </section>
      {/if}
    </main>
  </div>

  {#if appState.playerPosition === "bottom"}
    {@render playerBar()}
  {/if}
</div>

<CommandPalette />
<LinkModal />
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

<input
  bind:this={coverInputEl}
  type="file"
  accept="image/*"
  onchange={(e) => void handleCoverPicked(e)}
  class="hidden"
/>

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

{#if spotifyStore.toastMessage}
  <div
    class="spox-toast-enter fixed bottom-22 left-1/2 z-50 flex max-w-[min(560px,90vw)] -translate-x-1/2 items-center gap-3 rounded-xl bg-[#22242a] px-4 py-2 text-xs text-[#eceef2] shadow-[0_12px_32px_rgba(0,0,0,0.45)] ring-1 ring-white/[0.08] {spotifyStore.toastAction
      ? ''
      : 'pointer-events-none'}"
    role="status"
  >
    <span class="min-w-0 truncate">{spotifyStore.toastMessage}</span>
    {#if spotifyStore.toastAction}
      {@const action = spotifyStore.toastAction}
      <button
        type="button"
        onclick={() => {
          // Hiding it clears `action` as well.
          const { run } = action;
          spotifyStore.hideToast();
          run();
        }}
        class="shrink-0 rounded-lg bg-white/[0.08] px-2.5 py-1 text-[11px] font-medium text-[#5eead4] transition-colors hover:bg-white/[0.1]"
      >
        {action.label}
      </button>
    {/if}
  </div>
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

{#if sleepPanelOpen}
  <div
    class="fixed inset-0 z-40"
    role="presentation"
    onclick={() => (sleepPanelOpen = false)}
  >
    <div
      class="spox-pop-enter fixed right-24 {appState.playerPosition === 'bottom'
        ? 'bottom-22'
        : 'top-28'} w-52 rounded-2xl bg-[#202228] p-2 shadow-[0_16px_44px_rgba(0,0,0,0.55)] ring-1 ring-white/[0.08]"
      role="menu"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.key === "Escape" && (sleepPanelOpen = false)}
    >
      <div class="px-2.5 py-1.5 text-[11px] font-medium text-[#7c818d]">
        {t("Uyku Zamanlayıcısı")}
      </div>
      {#each [5, 15, 30, 45, 60] as mins (mins)}
        <button
          type="button"
          onclick={() => {
            void spotifyStore.setSleepTimer(mins);
            sleepPanelOpen = false;
          }}
          class="flex w-full items-center justify-between rounded-xl px-2.5 py-1.5 text-left text-xs text-[#d5d8e0] transition-colors hover:bg-white/[0.07] hover:text-white"
        >
          <span>{t("{0} dakika", mins)}</span>
        </button>
      {/each}
      <button
        type="button"
        onclick={() => {
          void spotifyStore.setSleepAfterSong();
          sleepPanelOpen = false;
        }}
        class="flex w-full items-center rounded-xl px-2.5 py-1.5 text-left text-xs text-[#d5d8e0] transition-colors hover:bg-white/[0.07] hover:text-white"
      >
        {t("Bu şarkı bitince")}
      </button>
      {#if spotifyStore.sleepTimerEndsAt || spotifyStore.sleepsAfterSong}
        <div class="my-1 h-px bg-white/[0.06]"></div>
        <button
          type="button"
          onclick={() => {
            void spotifyStore.setSleepTimer(null);
            sleepPanelOpen = false;
          }}
          class="flex w-full items-center rounded-xl px-2.5 py-1.5 text-left text-xs text-red-300 transition-colors hover:bg-red-500/15"
        >
          {t("Zamanlayıcıyı Kapat")}
        </button>
      {/if}
    </div>
  </div>
{/if}

{#if devicesPanelOpen}
  <div
    class="fixed inset-0 z-40"
    role="presentation"
    onclick={() => (devicesPanelOpen = false)}
  >
    <div
      class="spox-pop-enter fixed right-4 {appState.playerPosition === 'bottom'
        ? 'bottom-22'
        : 'top-28'} w-64 rounded-2xl bg-[#202228] p-2 shadow-[0_16px_44px_rgba(0,0,0,0.55)] ring-1 ring-white/[0.08]"
      role="menu"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.key === "Escape" && (devicesPanelOpen = false)}
    >
      <div class="flex items-center justify-between px-2.5 py-1.5">
        <span class="text-[11px] font-medium text-[#7c818d]">{t("Çalma Cihazı")}</span>
        <button
          type="button"
          onclick={() => void spotifyStore.refreshDevices()}
          class="text-[10.5px] text-[#8e939f] transition-colors hover:text-white"
        >
          {t("Yenile")}
        </button>
      </div>

      <button
        type="button"
        onclick={() => {
          void spotifyStore.activateLocalAudio();
          devicesPanelOpen = false;
        }}
        class="flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-left text-[12.5px] text-[#eceef2] transition-colors hover:bg-white/[0.07]"
      >
        <div class="flex items-center gap-2.5">
          <Icon name="device" size={14} class="text-[#2ec26b]" />
          <div>
            <div>Spox</div>
            <div class="text-[10.5px] text-[#7c818d]">
              {spotifyStore.localEngine?.running ? t("Bu bilgisayar • Yerel motor") : t("Yerel motoru başlat")}
            </div>
          </div>
        </div>
        {#if spotifyStore.playback?.device?.id === "local-spox" || (!spotifyStore.playback?.device && spotifyStore.localEngine?.running)}
          <Icon name="check" size={14} class="text-[#2ec26b]" />
        {/if}
      </button>

      {#if spotifyStore.devices.length > 0}
        <div class="my-1.5 h-px bg-white/[0.06]"></div>
        {#each spotifyStore.devices as dev (dev.id ?? dev.name)}
          <button
            type="button"
            onclick={() => {
              if (dev.id) void spotifyStore.selectDevice(dev.id);
              devicesPanelOpen = false;
            }}
            class="flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-left text-[12.5px] transition-colors hover:bg-white/[0.07] {dev.isActive
              ? 'text-[#eceef2]'
              : 'text-[#a2a7b2]'}"
          >
            <div class="min-w-0">
              <div class="truncate">{dev.name}</div>
              <div class="text-[10.5px] text-[#6d727e]">{dev.deviceType}</div>
            </div>
            {#if dev.isActive}
              <Icon name="check" size={14} class="shrink-0 text-[#2ec26b]" />
            {/if}
          </button>
        {/each}
      {/if}
    </div>
  </div>
{/if}

{#if trackMenuOpen && spotifyStore.playback?.track}
  {@const mTrack = spotifyStore.playback.track}
  {@const mDownloaded = spotifyStore.isTrackDownloaded(mTrack.id)}
  {@const mDownloading = spotifyStore.isTrackDownloading(mTrack.id)}
  {@const mWritablePlaylists = spotifyStore.editablePlaylists.filter((p) =>
    p.name.toLowerCase().includes(trackMenuPlaylistQuery.trim().toLowerCase())
  )}
  <div
    class="fixed inset-0 z-50"
    role="presentation"
    onclick={() => {
      trackMenuOpen = false;
      trackMenuShowPlaylists = false;
    }}
  >
    <div
      class="fixed left-4 z-50 w-60 rounded-2xl bg-[#1e2026] p-1.5 text-[12.5px] shadow-[0_18px_48px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08] {appState.playerPosition === 'bottom'
        ? 'bottom-[90px]'
        : 'top-[126px]'}"
      role="menu"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => {
        if (e.key === "Escape") {
          trackMenuOpen = false;
          trackMenuShowPlaylists = false;
        }
      }}
    >
      <div class="border-b border-white/[0.06] px-2.5 py-2">
        <div class="truncate text-xs font-medium text-[#eceef2]">{mTrack.name}</div>
        <div class="truncate text-[11px] text-[#7d828e]">{mTrack.artists.join(", ")}</div>
      </div>

      <div class="mt-1 space-y-0.5">
        <button
          type="button"
          disabled={mDownloading}
          onclick={() => {
            void spotifyStore.downloadTrack(mTrack);
            trackMenuOpen = false;
            trackMenuShowPlaylists = false;
          }}
          class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.07] disabled:opacity-50 {mDownloaded
            ? 'text-[#5eead4]'
            : 'text-[#d8dce3]'}"
        >
          <span class="flex items-center gap-2.5">
            <Icon name={mDownloaded ? "check" : "download"} size={13} />
            <span>
              {mDownloading ? t("İndiriliyor...") : mDownloaded ? t("İndirildi (Çevrimdışı)") : t("İndir (Önbelleğe Al)")}
            </span>
          </span>
        </button>

        <button
          type="button"
          onclick={() => (trackMenuShowPlaylists = !trackMenuShowPlaylists)}
          class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] transition-colors hover:bg-white/[0.07]"
        >
          <span class="flex items-center gap-2.5">
            <Icon name="plus" size={13} />
            <span>{t("Listeye Ekle")}</span>
          </span>
          <Icon name={trackMenuShowPlaylists ? "chevron-down" : "chevron-right"} size={12} class="text-[#7c818d]" />
        </button>

        {#if trackMenuShowPlaylists}
          <div class="rounded-xl bg-[#15161a] p-1.5">
            <input
              type="text"
              bind:value={trackMenuPlaylistQuery}
              placeholder={t("Liste ara...")}
              class="mb-1.5 w-full rounded-lg bg-[#111214] px-2 py-1 text-[11px] text-[#eceef2] placeholder-[#656a75] outline-none ring-1 ring-white/[0.06] focus:ring-[#38d9e8]/45"
            />
            <div class="max-h-56 space-y-0.5 overflow-y-auto pr-0.5">
              {#each mWritablePlaylists as pl (pl.id)}
                <button
                  type="button"
                  onclick={() => {
                    void spotifyStore.addToPlaylist(pl.id, pl.name, [mTrack]);
                    trackMenuOpen = false;
                    trackMenuShowPlaylists = false;
                    trackMenuPlaylistQuery = "";
                  }}
                  class="flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-[11.5px] text-[#c5c9d2] hover:bg-white/[0.07] hover:text-white"
                >
                  <span class="min-w-0 flex-1 truncate">{pl.name}</span>
                {#if spotifyStore.isPlaylistFullyDownloaded(pl.id)}
                  <span
                    class="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-[#38d9e8]/15 text-[#5eead4]"
                    title={t("Tamamı indirildi")}
                  >
                    <Icon name="check" size={9} />
                  </span>
                {/if}
                  {#if pl.collaborative}
                    <span class="shrink-0 text-[9.5px] text-[#5eead4]">{t("Ortak")}</span>
                  {/if}
                </button>
              {/each}
              {#if mWritablePlaylists.length === 0}
                <div class="px-2 py-2 text-center text-[11px] text-[#727783]">{t("Liste bulunamadı")}</div>
              {/if}
            </div>
            <button
              type="button"
              onclick={() => {
                trackMenuOpen = false;
                trackMenuShowPlaylists = false;
                trackMenuPlaylistQuery = "";
                openCreatePlaylistModal();
              }}
              class="mt-1 flex w-full items-center gap-2 border-t border-white/[0.06] px-2 pt-1.5 pb-0.5 text-left text-[11.5px] font-medium text-[#5eead4] hover:text-white"
            >
              <Icon name="plus" size={11} />
              <span>{t("Yeni Liste Oluştur")}</span>
            </button>
          </div>
        {/if}

        <button
          type="button"
          onclick={() => {
            void spotifyStore.copyShareLink(`https://open.spotify.com/track/${mTrack.id}`, t("Parça"));
            trackMenuOpen = false;
            trackMenuShowPlaylists = false;
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] transition-colors hover:bg-white/[0.07]"
        >
          <Icon name="link" size={13} />
          <span>{t("Bağlantıyı Kopyala")}</span>
        </button>

        <button
          type="button"
          onclick={() => {
            void spotifyStore.enqueueTracks([mTrack]);
            trackMenuOpen = false;
            trackMenuShowPlaylists = false;
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] transition-colors hover:bg-white/[0.07]"
        >
          <Icon name="queue" size={13} />
          <span>{t("Sıraya Ekle")}</span>
        </button>

        <PlayTimesItem
          track={mTrack}
          onDone={() => {
            trackMenuOpen = false;
            trackMenuShowPlaylists = false;
          }}
        />

        <button
          type="button"
          onclick={() => {
            void spotifyStore.startRadioForSeed(mTrack.uri, mTrack.name);
            trackMenuOpen = false;
            trackMenuShowPlaylists = false;
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#d8dce3] transition-colors hover:bg-white/[0.07]"
        >
          <Icon name="podcast" size={13} />
          <span>{t("Şarkı Radyosuna Git")}</span>
        </button>

        <div class="my-1 h-px bg-white/[0.06]"></div>

        <button
          type="button"
          onclick={() => {
            tabsStore.toggleLyricsMain();
            trackMenuOpen = false;
            trackMenuShowPlaylists = false;
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#b7bcc6] transition-colors hover:bg-white/[0.07] hover:text-white"
        >
          <Icon name="lyrics" size={13} />
          <span>{t("Şarkı Sözleri")}</span>
        </button>

        {#if mTrack.albumUri}
          <button
            type="button"
            onclick={() => {
              if (mTrack.albumUri) {
                tabsStore.openAlbumTab({ uri: mTrack.albumUri, name: mTrack.albumName });
              }
              trackMenuOpen = false;
              trackMenuShowPlaylists = false;
            }}
            class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[#b7bcc6] transition-colors hover:bg-white/[0.07] hover:text-white"
          >
            <Icon name="disc" size={13} />
            <span>{t("Albüme Git")}</span>
          </button>
        {/if}
      </div>
    </div>
  </div>
{/if}

{#snippet playerBar()}
  {@const currentTrack = spotifyStore.playback?.track}
  {@const activeDevice = spotifyStore.playback?.device}
  {@const playing = spotifyStore.isAuthenticated ? Boolean(spotifyStore.playback?.isPlaying) : appState.isPlaying}
  <footer class="grid h-[82px] shrink-0 grid-cols-[minmax(140px,1fr)_minmax(220px,460px)_minmax(140px,1fr)] items-center gap-2 overflow-hidden border-t border-white/[0.045] bg-[#151619] px-3.5 py-2 sm:gap-3 sm:px-4">
    <div class="flex min-w-0 items-center gap-3">
      {#if currentTrack?.albumImageUrl}
        <button
          type="button"
          onclick={() => {
            appState.rightPaneMode = "info";
            tabsStore.openNowPlayingSplit();
          }}
          class="shrink-0 overflow-hidden rounded-xl shadow-[0_6px_16px_rgba(0,0,0,0.4)] ring-1 ring-white/[0.08] transition-transform duration-150 hover:scale-[1.04]"
          title={t("Parça ve albüm bilgisini aç")}
        >
          <img
            src={cachedCoverUrl(currentTrack.albumImageUrl, 44)}
            alt={currentTrack.albumName}
            class="h-11 w-11 object-cover bg-white/[0.05]"
          />
        </button>
      {:else}
        <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-[#202228] text-[#6d727e] ring-1 ring-white/[0.05]">
          <Icon name="music" size={16} />
        </div>
      {/if}
      <div class="min-w-0">
        {#if currentTrack}
          <button
            type="button"
            onclick={() => {
              trackMenuOpen = !trackMenuOpen;
              trackMenuShowPlaylists = false;
            }}
            oncontextmenu={(e) => {
              e.preventDefault();
              trackMenuOpen = true;
              trackMenuShowPlaylists = false;
            }}
            class="group flex max-w-full items-center gap-1 text-left text-[13px] font-medium text-[#eceef2] transition-colors hover:text-[#5eead4]"
            title={t("Parça seçenekleri: İndir, Listeye Ekle, Kopyala...")}
          >
            <span class="truncate">{currentTrack.name}</span>
            <Icon name="more" size={12} class="shrink-0 text-[#6d727e] opacity-60 transition-opacity group-hover:opacity-100" />
          </button>
        {:else}
          <div class="truncate text-[13px] font-medium text-[#eceef2]">{t("Çalan parça yok")}</div>
        {/if}
        <div class="truncate text-[11.5px] text-[#7e838f]">
          {#if currentTrack}
            {#if currentTrack.artistUris?.[0]}
              <button
                type="button"
                onclick={() => {
                  const uri = currentTrack.artistUris?.[0];
                  if (uri) tabsStore.openArtistTab({ uri, name: currentTrack.artists[0] ?? t("Sanatçı") });
                }}
                class="hover:text-[#eceef2] hover:underline"
              >
                {currentTrack.artists.join(", ")}
              </button>
            {:else}
              {currentTrack.artists.join(", ")}
            {/if}
          {:else}
            {t("Dinlemek için bir parça seç")}
          {/if}
        </div>
      </div>

      {#if currentTrack && spotifyStore.isAuthenticated}
        {@const likedCurrent = spotifyStore.isTrackLiked(currentTrack.id)}
        <button
          type="button"
          onclick={() => spotifyStore.toggleLikeTrack(currentTrack)}
          class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-all duration-150 hover:bg-white/[0.06] active:scale-90 {likedCurrent
            ? 'text-[#2ec26b]'
            : 'text-[#7d828e] hover:text-[#eceef2]'}"
          title={likedCurrent ? t("Beğenilenlerden çıkar") : t("Beğen")}
          aria-label={t("Çalan parçayı beğen")}
        >
          <Icon name={likedCurrent ? "heart-filled" : "heart"} size={14} />
        </button>
      {/if}
    </div>

    <div class="flex w-full flex-col items-center gap-1.5">
      <div class="flex items-center gap-2.5">
        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.toggleShuffle()}
          class="relative flex h-8 w-8 items-center justify-center rounded-full transition-all duration-150 hover:bg-white/[0.07] active:scale-90 disabled:opacity-35 disabled:hover:bg-transparent {spotifyStore.shuffle
            ? 'text-[#38d9e8]'
            : 'text-[#848996] hover:text-[#eceef2]'}"
          title={withKeys(t("Karıştır"), "shuffle")}
          aria-label={t("Karıştır")}
        >
          <Icon name="shuffle" size={14} />
          {#if spotifyStore.shuffle}
            <span class="absolute bottom-0.5 h-1 w-1 rounded-full bg-[#38d9e8]"></span>
          {/if}
        </button>

        {#if currentTrack?.uri?.startsWith("spotify:episode:")}
          <button
            type="button"
            disabled={!spotifyStore.isAuthenticated}
            onclick={() =>
              void spotifyStore.seekTo(Math.max(0, (spotifyStore.playback?.progressMs ?? 0) - 15000))}
            class="flex h-7 items-center justify-center rounded-lg px-1.5 text-[10.5px] font-medium text-[#989da8] transition-colors hover:bg-white/[0.07] hover:text-white"
            title={t("15 saniye geri sar")}
          >
            -15s
          </button>
        {/if}

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.previous()}
          class="flex h-8 w-8 items-center justify-center rounded-full text-[#b5bac6] transition-all duration-150 hover:bg-white/[0.08] hover:text-white active:scale-90 disabled:opacity-35 disabled:hover:bg-transparent"
          title={withKeys(t("Önceki parça"), "previous")}
          aria-label={t("Önceki parça")}
        >
          <Icon name="prev" size={15} />
        </button>

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.togglePlayPause()}
          class="flex h-9 w-9 items-center justify-center rounded-full bg-[#eceef2] text-[#111214] shadow-[0_4px_16px_rgba(255,255,255,0.16)] transition-all duration-150 hover:scale-[1.07] hover:bg-white active:scale-95 disabled:opacity-40 disabled:shadow-none disabled:hover:scale-100"
          title={withKeys(t("Oynat / Duraklat"), "playPause")}
          aria-label={t("Oynat / Duraklat")}
        >
          <Icon name={playing ? "pause" : "play"} size={15} />
        </button>

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.next()}
          class="flex h-8 w-8 items-center justify-center rounded-full text-[#b5bac6] transition-all duration-150 hover:bg-white/[0.08] hover:text-white active:scale-90 disabled:opacity-35 disabled:hover:bg-transparent"
          title={withKeys(t("Sonraki parça"), "next")}
          aria-label={t("Sonraki parça")}
        >
          <Icon name="next" size={15} />
        </button>

        {#if currentTrack?.uri?.startsWith("spotify:episode:")}
          <button
            type="button"
            disabled={!spotifyStore.isAuthenticated}
            onclick={() =>
              void spotifyStore.seekTo(
                Math.min(
                  currentTrack.durationMs || 0,
                  (spotifyStore.playback?.progressMs ?? 0) + 15000
                )
              )}
            class="flex h-7 items-center justify-center rounded-lg px-1.5 text-[10.5px] font-medium text-[#989da8] transition-colors hover:bg-white/[0.07] hover:text-white"
            title={t("15 saniye ileri sar")}
          >
            +15s
          </button>
        {/if}

        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() => spotifyStore.cycleRepeat()}
          class="relative flex h-8 w-8 items-center justify-center rounded-full transition-all duration-150 hover:bg-white/[0.07] active:scale-90 disabled:opacity-35 disabled:hover:bg-transparent {spotifyStore.repeatMode !==
          'off'
            ? 'text-[#38d9e8]'
            : 'text-[#848996] hover:text-[#eceef2]'}"
          title={spotifyStore.repeatMode === "track"
            ? t("Tek parça tekrarı")
            : spotifyStore.repeatMode === "context"
              ? t("Liste tekrarı")
              : withKeys(t("Tekrarla"), "repeat")}
          aria-label={t("Tekrarla")}
        >
          <Icon name={spotifyStore.repeatMode === "track" ? "repeat-one" : "repeat"} size={14} />
          {#if spotifyStore.repeatMode !== "off"}
            <span class="absolute bottom-0.5 h-1 w-1 rounded-full bg-[#38d9e8]"></span>
          {/if}
        </button>
      </div>

      {#if currentTrack}
        {@const displayedProgress = isSeeking ? seekDraftMs : (spotifyStore.playback?.progressMs ?? 0)}
        {@const seekPct = currentTrack.durationMs > 0
          ? Math.min(100, Math.max(0, (displayedProgress / currentTrack.durationMs) * 100))
          : 0}
        <div class="flex w-full items-center gap-2.5">
          <span class="w-9 shrink-0 text-right text-[10.5px] tabular-nums text-[#7c818d]">
            {formatTime(displayedProgress)}
          </span>
          <input
            type="range"
            min="0"
            max={currentTrack.durationMs}
            value={displayedProgress}
            style="--progress: {seekPct}%;"
            oninput={(e) => {
              isSeeking = true;
              seekDraftMs = Number((e.currentTarget as HTMLInputElement).value);
            }}
            onchange={(e) => {
              const targetMs = Number((e.currentTarget as HTMLInputElement).value);
              seekDraftMs = targetMs;
              void spotifyStore.seekTo(targetMs);
              isSeeking = false;
            }}
            onpointercancel={() => {
              isSeeking = false;
            }}
            class="spox-slider flex-1"
            aria-label={t("Parça konumu")}
          />
          <span class="w-9 shrink-0 text-[10.5px] tabular-nums text-[#7c818d]">
            {formatTime(currentTrack.durationMs)}
          </span>
        </div>
      {/if}
    </div>

    <div class="flex min-w-0 items-center justify-end gap-1.5">
      {#if spotifyStore.isAuthenticated}
        {@const lyricsOpen = tabsStore.activeTab?.kind === "lyrics"}
        {@const splitIsNowPlaying =
          tabsStore.splitTab?.kind === "now-playing" || tabsStore.splitTab?.kind === "lyrics"}
        {@const displayedVolume = isDraggingVolume
          ? volumeDraft
          : spotifyStore.muted
            ? 0
            : spotifyStore.lastVolume}

        <button
          type="button"
          onclick={() => (sleepPanelOpen = !sleepPanelOpen)}
          class="hidden h-7 shrink-0 items-center gap-1 rounded-lg px-2 text-[11px] transition-colors lg:flex {spotifyStore.sleepTimerEndsAt || spotifyStore.sleepsAfterSong
            ? 'bg-white/[0.1] text-[#eceef2]'
            : 'text-[#8e939f] hover:bg-white/[0.05] hover:text-[#eceef2]'}"
          title={t("Uyku Zamanlayıcısı")}
          aria-label={t("Uyku Zamanlayıcısı")}
        >
          <Icon name="activity" size={13} />
          {#if spotifyStore.sleepTimerEndsAt}
            <span class="tabular-nums">{t("{0}dk", spotifyStore.sleepTimerRemainingMin)}</span>
          {:else if spotifyStore.sleepsAfterSong}
            <span>{t("Şarkı sonu")}</span>
          {/if}
        </button>

        <button
          type="button"
          onclick={() => tabsStore.toggleLyricsMain()}
          class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-colors {lyricsOpen
            ? 'bg-white/[0.1] text-[#eceef2]'
            : 'text-[#8e939f] hover:bg-white/[0.05] hover:text-[#eceef2]'}"
          title={t("Şarkı Sözleri (Büyük Ekran)")}
          aria-label={t("Şarkı Sözleri")}
        >
          <Icon name="lyrics" size={14} />
        </button>

        <button
          type="button"
          onclick={() => {
            if (splitIsNowPlaying && appState.rightPaneMode === "queue") {
              tabsStore.toggleSplit();
            } else {
              appState.rightPaneMode = "queue";
              tabsStore.openNowPlayingSplit();
            }
          }}
          class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-colors {splitIsNowPlaying && appState.rightPaneMode === 'queue'
            ? 'bg-white/[0.1] text-[#eceef2]'
            : 'text-[#8e939f] hover:bg-white/[0.05] hover:text-[#eceef2]'}"
          title={t("Çalma Sırası")}
          aria-label={t("Çalma Sırası")}
        >
          <Icon name="queue" size={14} />
        </button>

        <button
          type="button"
          onclick={() => {
            if (splitIsNowPlaying && appState.rightPaneMode === "info") {
              tabsStore.toggleSplit();
            } else {
              appState.rightPaneMode = "info";
              tabsStore.openNowPlayingSplit();
            }
          }}
          class="hidden h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-colors lg:flex {splitIsNowPlaying && appState.rightPaneMode === 'info'
            ? 'bg-white/[0.1] text-[#eceef2]'
            : 'text-[#8e939f] hover:bg-white/[0.05] hover:text-[#eceef2]'}"
          title={t("Parça ve Albüm Bilgisi")}
          aria-label={t("Parça ve Albüm Bilgisi")}
        >
          <Icon name="info" size={14} />
        </button>
        <button
          type="button"
          onclick={() => {
            devicesPanelOpen = !devicesPanelOpen;
            if (devicesPanelOpen) void spotifyStore.refreshDevices();
          }}
          class="flex h-8 items-center gap-1.5 rounded-xl px-2.5 text-[12px] transition-colors {devicesPanelOpen
            ? 'bg-white/[0.09] text-[#eceef2]'
            : 'text-[#8e939f] hover:bg-white/[0.05] hover:text-[#d5d8e0]'}"
          title={t("Çalma Cihazı")}
        >
          <Icon name="device" size={14} />
          <span class="hidden max-w-24 truncate xl:inline">
            {activeDevice?.name ?? (spotifyStore.localEngine?.running ? "Spox" : t("Cihazlar"))}
          </span>
        </button>

        <div
          class="hidden items-center gap-1.5 md:flex"
          onwheel={(e) => {
            e.preventDefault();
            void spotifyStore.nudgeVolume(e.deltaY < 0 ? 5 : -5);
          }}
        >
          <button
            type="button"
            onclick={() => spotifyStore.toggleMute()}
            class="flex h-7 w-7 items-center justify-center rounded-lg text-[#7d828e] hover:bg-white/[0.05] hover:text-[#eceef2]"
            title={spotifyStore.muted ? t("Sesi aç") : t("Sessize al")}
            aria-label={t("Sessize al")}
          >
            <Icon name={spotifyStore.muted ? "volume-mute" : "volume"} size={14} />
          </button>
          <input
            type="range"
            min="0"
            max="100"
            value={displayedVolume}
            style="--progress: {displayedVolume}%;"
            oninput={(e) => {
              const nextVol = Number((e.currentTarget as HTMLInputElement).value);
              isDraggingVolume = true;
              volumeDraft = nextVol;
              void spotifyStore.changeVolume(nextVol);
            }}
            onchange={(e) => {
              const nextVol = Number((e.currentTarget as HTMLInputElement).value);
              volumeDraft = nextVol;
              isDraggingVolume = false;
              void spotifyStore.changeVolume(nextVol);
            }}
            onpointerup={() => {
              isDraggingVolume = false;
            }}
            onpointercancel={() => {
              isDraggingVolume = false;
            }}
            class="spox-slider w-12 lg:w-16 xl:w-24"
            aria-label={t("Ses seviyesi")}
          />
        </div>
      {/if}

      <button
        type="button"
        onclick={() => (fullscreenPlayerOpen = true)}
        class="flex h-7 w-7 items-center justify-center rounded-lg text-[#7d828e] transition-colors hover:bg-white/[0.05] hover:text-[#d5d8e0]"
        title={withKeys(t("Tam Ekran Oynatıcı"), "fullscreen")}
        aria-label={t("Tam Ekran Oynatıcı")}
      >
        <Icon name="maximize" size={14} />
      </button>

      <button
        type="button"
        onclick={switchMiniPlayer}
        class="flex h-7 w-7 items-center justify-center rounded-lg text-[#7d828e] transition-colors hover:bg-white/[0.05] hover:text-[#d5d8e0]"
        title={withKeys(t("Mini Oynatıcı, her zaman üstte"), "mini")}
        aria-label={t("Mini Oynatıcı")}
      >
        <Icon name="mini" size={14} />
      </button>

      <button
        type="button"
        onclick={() => appState.togglePlayerPosition()}
        class="flex h-7 w-7 items-center justify-center rounded-lg text-[#7d828e] transition-colors hover:bg-white/[0.05] hover:text-[#d5d8e0]"
        title={t("Oynatıcı çubuğunu üste/alta taşı")}
        aria-label={t("Oynatıcı çubuğu konumu")}
      >
        <Icon name="swap" size={14} />
      </button>
    </div>
  </footer>
{/snippet}
