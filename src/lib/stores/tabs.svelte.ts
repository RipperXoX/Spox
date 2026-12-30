import { t } from "../i18n";

export type TabKind =
  | "home"
  | "foryou"
  | "library"
  | "liked"
  | "search"
  | "podcasts"
  | "playlist"
  | "artist"
  | "album"
  | "lyrics"
  | "activity"
  | "downloads"
  | "smart"
  | "recap"
  | "profile"
  | "user-profile"
  | "now-playing"
  | "settings";

export interface SpoxTab {
  id: string;
  title: string;
  kind: TabKind;
  pinned?: boolean;
  subtitle?: string;
  playlistId?: string;
  playlistUri?: string;
  imageUrl?: string | null;
  mosaicUrls?: string[];
  entityId?: string;
  entityUri?: string;
}

const TABS_STORAGE_KEY = "spox:tabs-session:v1";
const MAX_DYNAMIC_TABS = 30;

const DEFAULT_TABS: SpoxTab[] = [
  { id: "home", title: t("Ana Sayfa"), kind: "home", pinned: true },
  { id: "liked", title: t("Beğenilenler"), kind: "liked", pinned: true, subtitle: t("Sabitlenmiş Liste") },
  { id: "search", title: t("Keşfet & Ara"), kind: "search", pinned: true },
];

/** Pages of Spox itself. Their saved titles can be in the other language. */
const PAGE_TITLES: Partial<Record<TabKind, string>> = {
  home: t("Ana Sayfa"),
  foryou: t("Sana Özel"),
  library: t("Kitaplığın"),
  liked: t("Beğenilenler"),
  search: t("Keşfet & Ara"),
  downloads: t("İndirilenler"),
  activity: t("Etkinlik"),
  podcasts: t("Podcastler"),
  settings: t("Ayarlar"),
  lyrics: t("Şarkı Sözleri"),
  smart: t("Akıllı Listeler"),
  recap: t("Spox Özeti"),
  "now-playing": t("Çalan Parça"),
};
const PAGE_SUBTITLES: Partial<Record<TabKind, string>> = {
  liked: t("Sabitlenmiş Liste"),
  downloads: t("Yerel Önbellek"),
};

interface PersistedTabs {
  tabs: SpoxTab[];
  activeTabId: string;
  splitTabId: string | null;
}

function loadTabsSession(): PersistedTabs | null {
  if (typeof localStorage === "undefined") return null;
  try {
    const raw = localStorage.getItem(TABS_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as PersistedTabs;
    if (!Array.isArray(parsed.tabs) || parsed.tabs.length === 0) return null;
    return parsed;
  } catch {
    return null;
  }
}

class TabsStore {
  tabs = $state<SpoxTab[]>([...DEFAULT_TABS]);
  activeTabId = $state<string>("home");
  splitTabId = $state<string | null>(null);
  history = $state<string[]>(["home"]);
  historyIndex = $state<number>(0);

  constructor() {
    const saved = loadTabsSession();
    if (saved) {
      this.tabs = saved.tabs.slice(-MAX_DYNAMIC_TABS - 5).map((tab) => ({
        ...tab,
        title: tab.id === "profile" ? t("Profil") : (PAGE_TITLES[tab.kind] ?? tab.title),
        subtitle: PAGE_SUBTITLES[tab.kind] ?? tab.subtitle,
      }));
      // Always open on Ana Sayfa ("home") when Spox starts.
      this.activeTabId = "home";
      this.splitTabId =
        saved.splitTabId &&
        saved.splitTabId !== "home" &&
        saved.tabs.some((t) => t.id === saved.splitTabId)
          ? saved.splitTabId
          : null;
      this.history = ["home"];
      this.historyIndex = 0;
    }
  }

  private isValidMainTab(id: string): boolean {
    return this.tabs.some((t) => t.id === id && t.kind !== "now-playing");
  }

  get canGoBack(): boolean {
    for (let i = this.historyIndex - 1; i >= 0; i -= 1) {
      if (this.isValidMainTab(this.history[i])) return true;
    }
    return false;
  }

  get canGoForward(): boolean {
    for (let i = this.historyIndex + 1; i < this.history.length; i += 1) {
      if (this.isValidMainTab(this.history[i])) return true;
    }
    return false;
  }

  private pushHistory(id: string) {
    if (this.history[this.historyIndex] === id) return;
    const trimmed = this.history.slice(0, this.historyIndex + 1);
    trimmed.push(id);
    if (trimmed.length > 40) trimmed.shift();
    this.history = trimmed;
    this.historyIndex = trimmed.length - 1;
  }

  private pruneHistory() {
    const next: string[] = [];
    let nextIdx = 0;
    for (let i = 0; i < this.history.length; i += 1) {
      const id = this.history[i];
      if (!this.isValidMainTab(id)) continue;
      if (next[next.length - 1] !== id) {
        next.push(id);
      }
      if (i <= this.historyIndex) {
        nextIdx = next.length - 1;
      }
    }
    if (next.length === 0) {
      this.history = [this.activeTabId];
      this.historyIndex = 0;
    } else {
      this.history = next;
      this.historyIndex = Math.max(0, Math.min(nextIdx, next.length - 1));
    }
  }

  private evictOverflowTabs() {
    const dynamic = this.tabs.filter(
      (t) =>
        !t.pinned &&
        t.id !== this.activeTabId &&
        t.id !== this.splitTabId &&
        t.kind !== "lyrics" &&
        t.kind !== "now-playing"
    );
    if (dynamic.length <= MAX_DYNAMIC_TABS) return;
    const removeCount = dynamic.length - MAX_DYNAMIC_TABS;
    const toRemove = new Set(dynamic.slice(0, removeCount).map((t) => t.id));
    this.tabs = this.tabs.filter((t) => !toRemove.has(t.id));
    this.pruneHistory();
  }

  goBack() {
    for (let i = this.historyIndex - 1; i >= 0; i -= 1) {
      const targetId = this.history[i];
      if (targetId && this.isValidMainTab(targetId)) {
        this.historyIndex = i;
        this.activeTabId = targetId;
        if (this.splitTabId === targetId) this.splitTabId = null;
        this.persist();
        return;
      }
    }
  }

  goForward() {
    for (let i = this.historyIndex + 1; i < this.history.length; i += 1) {
      const targetId = this.history[i];
      if (targetId && this.isValidMainTab(targetId)) {
        this.historyIndex = i;
        this.activeTabId = targetId;
        if (this.splitTabId === targetId) this.splitTabId = null;
        this.persist();
        return;
      }
    }
  }

  resetUserTabs() {
    this.tabs = [...DEFAULT_TABS];
    this.activeTabId = "home";
    this.splitTabId = null;
    this.history = ["home"];
    this.historyIndex = 0;
    this.persist();
  }

  private persist() {
    if (typeof localStorage === "undefined") return;
    try {
      const payload: PersistedTabs = {
        tabs: this.tabs,
        activeTabId: this.activeTabId,
        splitTabId: this.splitTabId,
      };
      localStorage.setItem(TABS_STORAGE_KEY, JSON.stringify(payload));
    } catch {
      // ignore storage errors
    }
  }

  get activeTab(): SpoxTab | undefined {
    return this.tabs.find((t) => t.id === this.activeTabId);
  }

  get splitTab(): SpoxTab | undefined {
    return this.splitTabId ? this.tabs.find((t) => t.id === this.splitTabId) : undefined;
  }

  setActive(id: string) {
    if (!this.isValidMainTab(id)) return;
    this.activeTabId = id;
    if (this.splitTabId === id) {
      this.splitTabId = null;
    }
    this.pushHistory(id);
    this.persist();
  }

  openTab(tab: SpoxTab) {
    const existing = this.tabs.find((t) => t.id === tab.id);
    if (!existing) {
      this.tabs.push(tab);
      this.evictOverflowTabs();
    }
    if (tab.kind === "now-playing") {
      this.splitTabId = tab.id;
    } else {
      this.activeTabId = tab.id;
      if (this.splitTabId === tab.id) {
        this.splitTabId = null;
      }
      this.pushHistory(tab.id);
    }
    this.persist();
  }

  toggleLyricsMain() {
    if (this.activeTabId === "lyrics") {
      if (this.canGoBack) {
        this.goBack();
      } else {
        this.setActive("home");
      }
      return;
    }
    this.openTab({ id: "lyrics", title: t("Şarkı Sözleri"), kind: "lyrics" });
  }

  openPlaylistTab(
    playlist: {
      id: string;
      uri: string;
      name: string;
      ownerName?: string;
      imageUrl?: string | null;
      mosaicUrls?: string[];
    },
    options?: boolean | { inSplit?: boolean; background?: boolean }
  ) {
    this.recordPlaylistVisit(playlist.id);
    const opts = typeof options === "boolean" ? { inSplit: options } : (options ?? {});
    const id = `playlist:${playlist.id}`;
    const existing = this.tabs.find((t) => t.id === id);
    if (!existing) {
      this.tabs.push({
        id,
        title: playlist.name,
        kind: "playlist",
        playlistId: playlist.id,
        playlistUri: playlist.uri,
        subtitle: playlist.ownerName,
        imageUrl: playlist.imageUrl ?? null,
        mosaicUrls: playlist.mosaicUrls,
      });
      this.evictOverflowTabs();
    } else {
      if (playlist.imageUrl && !existing.imageUrl) {
        existing.imageUrl = playlist.imageUrl;
      }
      if (playlist.mosaicUrls?.length && !existing.mosaicUrls?.length) {
        existing.mosaicUrls = playlist.mosaicUrls;
      }
    }
    if (opts.inSplit && id !== this.activeTabId) {
      this.splitTabId = id;
    } else if (!opts.background) {
      this.activeTabId = id;
      if (this.splitTabId === id) {
        this.splitTabId = null;
      }
      this.pushHistory(id);
    }
    this.persist();
  }

  recordPlaylistVisit(playlistId: string) {
    if (typeof localStorage === "undefined" || !playlistId) return;
    try {
      const key = "spox:playlist-plays:v1";
      const raw = localStorage.getItem(key);
      const map: Record<string, number> = raw ? (JSON.parse(raw) as Record<string, number>) : {};
      map[playlistId] = (map[playlistId] ?? 0) + 1;
      localStorage.setItem(key, JSON.stringify(map));
    } catch {
      // ignore storage errors
    }
  }

  renamePlaylistTab(playlistId: string, nextTitle: string) {
    const tab = this.tabs.find((t) => t.id === `playlist:${playlistId}`);
    if (tab) {
      tab.title = nextTitle;
      this.persist();
    }
  }

  setPlaylistTabCover(playlistId: string, imageUrl: string | null) {
    const tab = this.tabs.find((t) => t.id === `playlist:${playlistId}`);
    if (tab) {
      tab.imageUrl = imageUrl;
      tab.mosaicUrls = undefined;
      this.persist();
    }
  }

  openArtistTab(artist: { id?: string; uri: string; name: string }) {
    const cleanId = artist.id || artist.uri.split(":").pop() || artist.uri;
    const id = `artist:${cleanId}`;
    this.openTab({
      id,
      title: artist.name,
      kind: "artist",
      entityId: cleanId,
      entityUri: artist.uri.startsWith("spotify:artist:")
        ? artist.uri
        : `spotify:artist:${cleanId}`,
    });
  }

  openAlbumTab(album: { id?: string; uri: string; name: string }) {
    const cleanId = album.id || album.uri.split(":").pop() || album.uri;
    const id = `album:${cleanId}`;
    this.openTab({
      id,
      title: album.name,
      kind: "album",
      entityId: cleanId,
      entityUri: album.uri.startsWith("spotify:album:")
        ? album.uri
        : `spotify:album:${cleanId}`,
    });
  }

  closeTab(id: string) {
    const target = this.tabs.find((t) => t.id === id);
    if (!target || target.pinned) return;

    const idx = this.tabs.findIndex((t) => t.id === id);
    this.tabs = this.tabs.filter((t) => t.id !== id);

    if (this.splitTabId === id) {
      this.splitTabId = null;
    }
    if (this.activeTabId === id) {
      const next = this.tabs[Math.max(0, idx - 1)];
      this.activeTabId = next && next.kind !== "now-playing" ? next.id : "home";
    }
    this.pruneHistory();
    this.persist();
  }

  closeActiveTab() {
    this.closeTab(this.activeTabId);
  }

  cycleTab(delta: 1 | -1) {
    const navigable = this.tabs.filter((t) => t.kind !== "now-playing");
    if (navigable.length <= 1) return;
    const idx = navigable.findIndex((t) => t.id === this.activeTabId);
    const nextIdx = (idx + delta + navigable.length) % navigable.length;
    this.activeTabId = navigable[nextIdx].id;
    this.pushHistory(this.activeTabId);
    this.persist();
  }

  reorderTab(sourceId: string, targetId: string) {
    if (sourceId === targetId) return;
    const fromIdx = this.tabs.findIndex((t) => t.id === sourceId);
    const toIdx = this.tabs.findIndex((t) => t.id === targetId);
    if (fromIdx === -1 || toIdx === -1) return;

    if (Boolean(this.tabs[fromIdx].pinned) !== Boolean(this.tabs[toIdx].pinned)) {
      return;
    }

    const updated = [...this.tabs];
    const [moved] = updated.splice(fromIdx, 1);
    updated.splice(toIdx, 0, moved);
    this.tabs = updated;
    this.persist();
  }

  togglePin(id: string) {
    const tab = this.tabs.find((t) => t.id === id);
    if (!tab) return;
    tab.pinned = !tab.pinned;
    this.tabs = [...this.tabs].sort((a, b) => Number(Boolean(b.pinned)) - Number(Boolean(a.pinned)));
    this.persist();
  }

  openDownloadsTab() {
    this.openTab({
      id: "downloads",
      title: t("İndirilenler"),
      kind: "downloads",
      subtitle: t("Yerel Önbellek"),
    });
  }

  openUserProfileTab(user: { id: string; name: string }) {
    const cleanId = user.id.split(":").pop() || user.id;
    this.openTab({
      id: `user:${cleanId}`,
      title: user.name || cleanId,
      kind: "user-profile",
      entityId: cleanId,
      entityUri: `spotify:user:${cleanId}`,
    });
  }

  openNowPlayingSplit() {
    const nowPlayingId = "now-playing";
    if (!this.tabs.some((t) => t.id === nowPlayingId)) {
      this.tabs.push({ id: nowPlayingId, title: t("Çalan Parça"), kind: "now-playing" });
    }
    this.splitTabId = nowPlayingId;
    this.persist();
  }

  toggleSplit(tabId?: string) {
    if (this.splitTabId && (!tabId || this.splitTabId === tabId)) {
      this.splitTabId = null;
      this.persist();
      return;
    }
    if (tabId && tabId !== this.activeTabId) {
      this.splitTabId = tabId;
      this.persist();
      return;
    }
    this.openNowPlayingSplit();
  }
}

export const tabsStore = new TabsStore();
