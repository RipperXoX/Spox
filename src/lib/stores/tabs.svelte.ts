export type TabKind =
  | "home"
  | "liked"
  | "search"
  | "podcasts"
  | "playlist"
  | "artist"
  | "album"
  | "lyrics"
  | "settings";

export interface SpoxTab {
  id: string;
  title: string;
  kind: TabKind;
  pinned?: boolean;
  subtitle?: string;
  playlistId?: string;
  playlistUri?: string;
  entityId?: string;
  entityUri?: string;
}

const TABS_STORAGE_KEY = "spox:tabs-session:v1";

interface PersistedTabs {
  tabs: SpoxTab[];
  activeTabId: string;
  splitTabId: string | null;
}

const DEFAULT_TABS: SpoxTab[] = [
  { id: "home", title: "Ana Sayfa", kind: "home", pinned: true },
  { id: "liked", title: "Beğenilenler", kind: "liked", pinned: true, subtitle: "Sabitlenmiş Liste" },
  { id: "search", title: "Keşfet & Ara", kind: "search" },
];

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
      this.tabs = saved.tabs;
      this.activeTabId = saved.tabs.some((t) => t.id === saved.activeTabId)
        ? saved.activeTabId
        : saved.tabs[0].id;
      this.splitTabId =
        saved.splitTabId && saved.tabs.some((t) => t.id === saved.splitTabId)
          ? saved.splitTabId
          : null;
      this.history = [this.activeTabId];
      this.historyIndex = 0;
    }
  }

  get canGoBack(): boolean {
    return this.historyIndex > 0;
  }

  get canGoForward(): boolean {
    return this.historyIndex < this.history.length - 1;
  }

  private pushHistory(id: string) {
    if (this.history[this.historyIndex] === id) return;
    const trimmed = this.history.slice(0, this.historyIndex + 1);
    trimmed.push(id);
    if (trimmed.length > 40) trimmed.shift();
    this.history = trimmed;
    this.historyIndex = trimmed.length - 1;
  }

  goBack() {
    if (!this.canGoBack) return;
    const nextIndex = this.historyIndex - 1;
    const targetId = this.history[nextIndex];
    if (targetId && this.tabs.some((t) => t.id === targetId)) {
      this.historyIndex = nextIndex;
      this.activeTabId = targetId;
      this.persist();
    }
  }

  goForward() {
    if (!this.canGoForward) return;
    const nextIndex = this.historyIndex + 1;
    const targetId = this.history[nextIndex];
    if (targetId && this.tabs.some((t) => t.id === targetId)) {
      this.historyIndex = nextIndex;
      this.activeTabId = targetId;
      this.persist();
    }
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
    if (!this.tabs.some((t) => t.id === id)) return;
    this.activeTabId = id;
    this.pushHistory(id);
    this.persist();
  }

  openTab(tab: SpoxTab) {
    const existing = this.tabs.find((t) => t.id === tab.id);
    if (!existing) {
      this.tabs.push(tab);
    }
    this.activeTabId = tab.id;
    this.pushHistory(tab.id);
    this.persist();
  }

  openPlaylistTab(
    playlist: { id: string; uri: string; name: string; ownerName?: string },
    options?: boolean | { inSplit?: boolean; background?: boolean }
  ) {
    const opts = typeof options === "boolean" ? { inSplit: options } : (options ?? {});
    const id = `playlist:${playlist.id}`;
    if (!this.tabs.some((t) => t.id === id)) {
      this.tabs.push({
        id,
        title: playlist.name,
        kind: "playlist",
        playlistId: playlist.id,
        playlistUri: playlist.uri,
        subtitle: playlist.ownerName,
      });
    }
    if (opts.inSplit && id !== this.activeTabId) {
      this.splitTabId = id;
    } else if (!opts.background) {
      this.activeTabId = id;
      this.pushHistory(id);
    }
    this.persist();
  }

  renamePlaylistTab(playlistId: string, nextTitle: string) {
    const tab = this.tabs.find((t) => t.id === `playlist:${playlistId}`);
    if (tab) {
      tab.title = nextTitle;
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
      this.activeTabId = next ? next.id : "home";
    }
    this.persist();
  }

  closeActiveTab() {
    this.closeTab(this.activeTabId);
  }

  cycleTab(delta: 1 | -1) {
    if (this.tabs.length <= 1) return;
    const idx = this.tabs.findIndex((t) => t.id === this.activeTabId);
    const nextIdx = (idx + delta + this.tabs.length) % this.tabs.length;
    this.activeTabId = this.tabs[nextIdx].id;
    this.persist();
  }

  reorderTab(sourceId: string, targetId: string) {
    if (sourceId === targetId) return;
    const fromIdx = this.tabs.findIndex((t) => t.id === sourceId);
    const toIdx = this.tabs.findIndex((t) => t.id === targetId);
    if (fromIdx === -1 || toIdx === -1) return;

    // Keep pinned tabs grouped on the left and unpinned on the right.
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
    const lyricsId = "lyrics";
    if (!this.tabs.some((t) => t.id === lyricsId)) {
      this.tabs.push({ id: lyricsId, title: "Şarkı Sözleri", kind: "lyrics" });
    }
    this.splitTabId = lyricsId;
    this.persist();
  }
}

export const tabsStore = new TabsStore();
