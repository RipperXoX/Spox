import { language, t } from "../i18n";
import { getLikedTags, type LikedTags, type TrackItem } from "../ipc/commands";

/** Spotify names moods in English. Most genres have the same name everywhere. */
const NAMES: Record<string, string> = {
  acoustic: t("Akustik"),
  "alternative pop": t("Alternatif Pop"),
  "alternative rock": t("Alternatif Rock"),
  beats: t("Beat"),
  calm: t("Sakin"),
  chill: t("Rahatlatıcı"),
  classical: t("Klasik#muzik"),
  dance: t("Dans"),
  dark: t("Karanlık"),
  emotional: t("Duygusal"),
  energetic: t("Enerjik"),
  focus: t("Odaklanma"),
  happy: t("Mutlu"),
  instrumental: t("Enstrümantal"),
  love: t("Aşk"),
  melancholic: t("Melankolik"),
  melancholy: t("Melankolik"),
  mellow: t("Yumuşak#ruh"),
  nostalgic: t("Nostaljik"),
  party: t("Parti"),
  peaceful: t("Huzurlu"),
  quiet: t("Sessiz"),
  romantic: t("Romantik"),
  sad: t("Hüzünlü"),
  sleep: t("Uyku"),
  slow: t("Yavaş"),
  soothing: t("Dinlendirici"),
  soundtrack: t("Film Müziği"),
  tranquil: t("Dingin"),
  turkish: t("Türkçe"),
  "turkish hip hop": t("Türkçe Rap"),
  "turkish hip-hop": t("Türkçe Rap"),
  "turkish pop": t("Türkçe Pop"),
  "turkish rap": t("Türkçe Rap"),
  "turkish rock": t("Türkçe Rock"),
  upbeat: t("Hareketli"),
  workout: t("Spor"),
};

/** The genres and moods over the liked songs, as in Spotify's own app. */
class LikedFilter {
  private tags = $state.raw<LikedTags>({ filters: [], songs: {} });
  private asking = false;
  chosen = $state<string | null>(null);

  readonly filters = $derived(
    this.tags.filters.map(({ title, tag }) => ({
      title: (language !== "en" && NAMES[tag]) || title,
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
