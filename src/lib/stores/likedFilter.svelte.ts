import { locale } from "../i18n";
import { getLikedTags, type LikedTags, type TrackItem } from "../ipc/commands";

/** Spotify names moods in English. Genres have the same name everywhere. */
const TURKISH: Record<string, string> = {
  acoustic: "Akustik",
  "alternative pop": "Alternatif Pop",
  "alternative rock": "Alternatif Rock",
  beats: "Beat",
  calm: "Sakin",
  chill: "Rahatlatıcı",
  classical: "Klasik",
  dance: "Dans",
  dark: "Karanlık",
  emotional: "Duygusal",
  energetic: "Enerjik",
  focus: "Odaklanma",
  happy: "Mutlu",
  instrumental: "Enstrümantal",
  love: "Aşk",
  melancholic: "Melankolik",
  melancholy: "Melankolik",
  mellow: "Yumuşak",
  nostalgic: "Nostaljik",
  party: "Parti",
  peaceful: "Huzurlu",
  quiet: "Sessiz",
  romantic: "Romantik",
  sad: "Hüzünlü",
  sleep: "Uyku",
  slow: "Yavaş",
  soothing: "Dinlendirici",
  soundtrack: "Film Müziği",
  tranquil: "Dingin",
  turkish: "Türkçe",
  "turkish hip hop": "Türkçe Rap",
  "turkish hip-hop": "Türkçe Rap",
  "turkish pop": "Türkçe Pop",
  "turkish rap": "Türkçe Rap",
  "turkish rock": "Türkçe Rock",
  upbeat: "Hareketli",
  workout: "Spor",
};

/** The genres and moods over the liked songs, as in Spotify's own app. */
class LikedFilter {
  private tags = $state.raw<LikedTags>({ filters: [], songs: {} });
  private asking = false;
  chosen = $state<string | null>(null);

  readonly filters = $derived(
    this.tags.filters.map(({ title, tag }) => ({
      title: (locale === "tr" && TURKISH[tag]) || title,
      tag,
    }))
  );

  /** Quick after the first time: only new songs are asked for. */
  async load() {
    if (this.asking) return;
    this.asking = true;
    try {
      this.tags = await getLikedTags();
      if (!this.tags.filters.some(({ tag }) => tag === this.chosen)) this.chosen = null;
    } catch {
      // Without them the page is as it was. Opening it again asks again.
    } finally {
      this.asking = false;
    }
  }

  toggle(tag: string) {
    this.chosen = this.chosen === tag ? null : tag;
  }

  songs(tracks: TrackItem[]): TrackItem[] {
    const tag = this.chosen;
    return tag ? tracks.filter(({ id }) => this.tags.songs[id]?.includes(tag)) : tracks;
  }

  clear() {
    this.tags = { filters: [], songs: {} };
    this.chosen = null;
  }
}

export const likedFilter = new LikedFilter();
