import { errorMessage } from "../errorMessage";
import { getNotifications, type NotificationItem } from "../ipc/commands";

const SEEN_KEY = "spox:seen-releases:v1";
const MAX_SEEN = 400;
const FRESH_MS = 30 * 60_000;

function loadSeen(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(SEEN_KEY) ?? "[]");
    return Array.isArray(saved) ? saved.filter((uri) => typeof uri === "string") : [];
  } catch {
    return [];
  }
}

/** New releases of the artists and podcasts the user follows. */
class NotificationsStore {
  items = $state<NotificationItem[]>([]);
  loading = $state(false);
  error = $state<string | null>(null);
  private seen = $state<string[]>(loadSeen());
  private loadedAt = 0;
  private request = 0;

  isUnseen(item: NotificationItem): boolean {
    return item.isNew && !this.seen.includes(item.uri);
  }

  get unseenCount(): number {
    return this.items.filter((item) => this.isUnseen(item)).length;
  }

  /** Only a list that arrived counts as loaded, so a failure is tried again. */
  async load(force = false) {
    if (this.loading) return;
    if (!force && this.loadedAt > 0 && Date.now() - this.loadedAt < FRESH_MS) return;
    const request = ++this.request;
    this.loading = true;
    try {
      const items = await getNotifications(force || this.loadedAt > 0);
      if (request !== this.request) return;
      this.items = items;
      this.error = null;
      this.loadedAt = Date.now();
    } catch (err) {
      if (request === this.request) this.error = errorMessage(err);
    } finally {
      if (request === this.request) this.loading = false;
    }
  }

  markAllSeen() {
    const uris = this.items.map((item) => item.uri);
    this.seen = [...uris, ...this.seen.filter((uri) => !uris.includes(uri))].slice(0, MAX_SEEN);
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
    this.loading = false;
    this.error = null;
    this.loadedAt = 0;
  }
}

export const notificationsStore = new NotificationsStore();
