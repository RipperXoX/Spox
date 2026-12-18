export type TabKind = "home" | "liked" | "search" | "playlist" | "lyrics" | "settings";

export interface SpoxTab {
  id: string;
  title: string;
  kind: TabKind;
  pinned?: boolean;
  subtitle?: string;
  playlistId?: string;
  playlistUri?: string;
}

class TabsStore {
  tabs = $state<SpoxTab[]>([
    { id: "home", title: "Ana Sayfa", kind: "home", pinned: true },
    { id: "liked", title: "Beğenilenler", kind: "liked", pinned: true, subtitle: "Sabitlenmiş Liste" },
    { id: "search", title: "Keşfet & Ara", kind: "search" },
  ]);

  activeTabId = $state<string>("home");
  splitTabId = $state<string | null>(null);

  get activeTab(): SpoxTab | undefined {
    return this.tabs.find((t) => t.id === this.activeTabId);
  }

  get splitTab(): SpoxTab | undefined {
    return this.splitTabId ? this.tabs.find((t) => t.id === this.splitTabId) : undefined;
  }

  openTab(tab: SpoxTab) {
    const existing = this.tabs.find((t) => t.id === tab.id);
    if (!existing) {
      this.tabs.push(tab);
    }
    this.activeTabId = tab.id;
  }

  openPlaylistTab(playlist: { id: string; uri: string; name: string; ownerName?: string }) {
    this.openTab({
      id: `playlist:${playlist.id}`,
      title: playlist.name,
      kind: "playlist",
      playlistId: playlist.id,
      playlistUri: playlist.uri,
      subtitle: playlist.ownerName,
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
  }

  togglePin(id: string) {
    const tab = this.tabs.find((t) => t.id === id);
    if (!tab) return;
    tab.pinned = !tab.pinned;
    this.tabs.sort((a, b) => Number(Boolean(b.pinned)) - Number(Boolean(a.pinned)));
  }

  toggleSplit(tabId?: string) {
    if (this.splitTabId && (!tabId || this.splitTabId === tabId)) {
      this.splitTabId = null;
      return;
    }
    if (tabId && tabId !== this.activeTabId) {
      this.splitTabId = tabId;
      return;
    }
    const lyricsId = "lyrics";
    if (!this.tabs.some((t) => t.id === lyricsId)) {
      this.tabs.push({ id: lyricsId, title: "Şarkı Sözleri", kind: "lyrics" });
    }
    this.splitTabId = lyricsId;
  }
}

export const tabsStore = new TabsStore();
