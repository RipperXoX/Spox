import { errorMessage } from "../errorMessage";
import {
  getNotifications,
  getPeopleNews,
  type NotificationItem,
  type PersonNews,
  type WatchedList,
} from "../ipc/commands";

const SEEN_KEY = "spox:seen-releases:v1";
const MAX_SEEN = 400;
const FRESH_MS = 30 * 60_000;
/// Someone who opens the bell wants to see who has just followed them.
const PEOPLE_FRESH_MS = 3 * 60_000;
/// Older news of people is shown, but the bell does not count it.
const PEOPLE_NEW_MS = 7 * 24 * 60 * 60_000;

function loadSeen(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(SEEN_KEY) ?? "[]");
    return Array.isArray(saved) ? saved.filter((uri) => typeof uri === "string") : [];
  } catch {
    return [];
  }
}

/** New releases of the artists and podcasts the user follows, and what people did with the lists. */
class NotificationsStore {
  items = $state<NotificationItem[]>([]);
  people = $state<PersonNews[]>([]);
  loading = $state(false);
  error = $state<string | null>(null);
  /** The playlists whose people are looked at. Set by the app, which knows them. */
  watchedLists: () => WatchedList[] = () => [];
  private seen = $state<string[]>(loadSeen());
  private loadedAt = 0;
  private peopleLoadedAt = 0;
  private request = 0;

  isUnseen(item: NotificationItem): boolean {
    return item.isNew && !this.seen.includes(item.uri);
  }

  isPersonUnseen(news: PersonNews): boolean {
    return Date.now() - news.atMs < PEOPLE_NEW_MS && !this.seen.includes(news.id);
  }

  get unseenCount(): number {
    return (
      this.items.filter((item) => this.isUnseen(item)).length +
      this.people.filter((news) => this.isPersonUnseen(news)).length
    );
  }

  /** Only a list that arrived counts as loaded, so a failure is tried again. */
  async load(force = false) {
    if (this.loading) return;
    const stale = (at: number, fresh: number) => force || at === 0 || Date.now() - at >= fresh;
    const releases = stale(this.loadedAt, FRESH_MS);
    const people = stale(this.peopleLoadedAt, PEOPLE_FRESH_MS);
    if (!releases && !people) return;
    const request = ++this.request;
    this.loading = true;
    await Promise.all([
      releases ? this.loadReleases(request, force) : null,
      people ? this.loadPeople(request, this.watchedLists()) : null,
    ]);
    if (request === this.request) this.loading = false;
  }

  private async loadReleases(request: number, force: boolean) {
    try {
      const items = await getNotifications(force || this.loadedAt > 0);
      if (request !== this.request) return;
      this.items = items;
      this.error = null;
      this.loadedAt = Date.now();
    } catch (err) {
      if (request === this.request) this.error = errorMessage(err);
    }
  }

  private async loadPeople(request: number, lists: WatchedList[]) {
    try {
      const people = await getPeopleNews(lists);
      if (request !== this.request) return;
      this.people = people;
      // Without lists only the followers were looked at. The lists may still be loading.
      if (lists.length > 0) this.peopleLoadedAt = Date.now();
    } catch {
      // The releases are still there, and the next look tries again.
    }
  }

  markAllSeen() {
    const shown = [...this.people.map((news) => news.id), ...this.items.map((item) => item.uri)];
    this.seen = [...shown, ...this.seen.filter((uri) => !shown.includes(uri))].slice(0, MAX_SEEN);
    try {
      localStorage.setItem(SEEN_KEY, JSON.stringify(this.seen));
    } catch {
      // Without storage they count as new again after a restart.
    }
  }

  /** For another account. */
  reset() {
    this.request += 1;
    this.items = [];
    this.people = [];
    this.loading = false;
    this.error = null;
    this.loadedAt = 0;
    this.peopleLoadedAt = 0;
  }
}

export const notificationsStore = new NotificationsStore();
