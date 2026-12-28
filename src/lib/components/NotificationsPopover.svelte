<script lang="ts">
  import { locale, t } from "../i18n";
  import { cachedCoverUrl, type NotificationItem, type PersonNews, type UpdateInfo } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { notificationsStore } from "../stores/notifications.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    update: UpdateInfo | null;
    onInstallUpdate: () => void;
  }

  let { update, onInstallUpdate }: Props = $props();

  type Filter = "all" | "people" | "music" | "podcasts";
  type Row = { id: string; filter: Filter; day: string; item?: NotificationItem; news?: PersonNews };

  let open = $state(false);
  let filter = $state<Filter>("all");
  /// Marks of the list on screen. They stay until it is closed, although opening counts as seen.
  let unseenOnOpen = $state<Set<string>>(new Set());
  let rootEl = $state<HTMLDivElement | null>(null);

  const unseen = $derived(notificationsStore.unseenCount + (update ? 1 : 0));
  const FILTERS: [Filter, string][] = [
    ["all", t("Tümü")],
    ["people", t("Kişiler")],
    ["music", t("Müzik")],
    ["podcasts", "Podcast"],
  ];

  // Newest first. On one day the people come before the releases.
  const rows = $derived.by(() => {
    const people: Row[] = notificationsStore.people.map((news) => ({
      id: news.id,
      filter: "people",
      day: localDay(news.atMs),
      news,
    }));
    const releases: Row[] = notificationsStore.items.map((item) => ({
      id: item.uri,
      filter: isEpisode(item) ? "podcasts" : "music",
      day: item.releaseDate ?? "",
      item,
    }));
    return [...people, ...releases].sort((a, b) => b.day.localeCompare(a.day));
  });
  const filters = $derived(
    FILTERS.filter(([id]) => id === "all" || rows.some((row) => row.filter === id))
  );
  const active = $derived(filters.some(([id]) => id === filter) ? filter : "all");
  const shown = $derived(active === "all" ? rows : rows.filter((row) => row.filter === active));

  function localDay(ms: number): string {
    const at = new Date(ms);
    const two = (n: number) => String(n).padStart(2, "0");
    return `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`;
  }

  /** What follows the name. */
  function newsText(news: PersonNews): string {
    const list = `"${news.playlistName ?? ""}"`;
    const mine = spotifyStore.playlists.find((p) => p.id === news.playlistId)?.ownerName;
    const own = mine === spotifyStore.user?.id || mine === spotifyStore.user?.displayName;
    if (news.kind === "followed") return t("seni takip etmeye başladı");
    if (news.kind === "saved") return t("{0} listeni kaydetti", list);
    return t("{0} {1} {2} şarkı ekledi", list, own ? t("listene") : t("listesine"), news.count);
  }

  function newsName(news: PersonNews): string {
    return news.name ?? (news.kind === "saved" ? t("{0} kişi", news.count) : t("Bir Spotify kullanıcısı"));
  }

  function openNews(news: PersonNews) {
    open = false;
    const list = spotifyStore.playlists.find((p) => p.id === news.playlistId);
    if (news.kind === "added" && list) {
      tabsStore.openPlaylistTab(list);
    } else if (news.username) {
      tabsStore.openUserProfileTab({ id: news.username, name: news.name ?? news.username });
    } else if (list) {
      tabsStore.openPlaylistTab(list);
    }
  }

  function isEpisode(item: NotificationItem): boolean {
    return item.uri.startsWith("spotify:episode:");
  }

  function showAll() {
    unseenOnOpen = new Set([
      ...unseenOnOpen,
      ...notificationsStore.items.filter((i) => notificationsStore.isUnseen(i)).map((i) => i.uri),
      ...notificationsStore.people.filter((n) => notificationsStore.isPersonUnseen(n)).map((n) => n.id),
    ]);
    notificationsStore.markAllSeen();
  }

  async function load(force: boolean) {
    await notificationsStore.load(force);
    if (open) showAll();
  }

  function toggle() {
    open = !open;
    unseenOnOpen = new Set();
    if (!open) return;
    showAll();
    void load(false);
  }

  function openItem(item: NotificationItem) {
    open = false;
    if (!isEpisode(item)) {
      tabsStore.openAlbumTab({ uri: item.uri, name: item.title });
      return;
    }
    if (item.parentUri) {
      appState.showToOpen = {
        id: item.parentUri.slice(item.parentUri.lastIndexOf(":") + 1),
        uri: item.parentUri,
        name: item.subtitle,
        publisher: "",
        description: "",
        totalEpisodes: 0,
        imageUrl: item.imageUrl,
      };
    }
    tabsStore.openTab({ id: "podcasts", title: t("Podcastler"), kind: "podcasts" });
  }

  /** `date` may be only a year or a month. */
  function formatDate(date: string): string {
    const [year, month, day] = date.split("-").map(Number);
    if (!month) return date;
    const at = new Date(year, month - 1, day || 1);
    if (!day) return at.toLocaleDateString(locale, { month: "long", year: "numeric" });
    const today = new Date();
    const days = Math.round(
      (new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime() - at.getTime()) /
        86_400_000
    );
    if (days === 0) return t("Bugün");
    if (days === 1) return t("Dün");
    if (days > 1 && days < 7) return t("{0} gün önce", days);
    const sameYear = year === today.getFullYear();
    return at.toLocaleDateString(locale, {
      day: "numeric",
      month: "long",
      year: sameYear ? undefined : "numeric",
    });
  }

  $effect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (rootEl && !rootEl.contains(e.target as Node)) open = false;
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") open = false;
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  });
</script>

<div bind:this={rootEl} class="relative inline-flex">
  <button
    type="button"
    onclick={toggle}
    class="relative flex h-8 w-8 items-center justify-center rounded-lg transition-colors {open
      ? 'bg-white/[0.1] text-[#38d9e8]'
      : 'text-[#8e939f] hover:bg-white/[0.05] hover:text-[#eceef2]'}"
    title={t("Bildirimler")}
    aria-label={unseen > 0 ? t("Bildirimler, {0} yeni", unseen) : t("Bildirimler")}
    aria-expanded={open}
  >
    <Icon name="bell" size={14} />
    {#if unseen > 0 && !open}
      <span
        class="absolute -top-0.5 -right-0.5 flex h-3.5 min-w-3.5 items-center justify-center rounded-full bg-[#38d9e8] px-1 text-[9px] font-semibold tabular-nums text-[#111214]"
      >
        {unseen > 9 ? "9+" : unseen}
      </span>
    {/if}
  </button>

  {#if open}
    <div
      class="spox-pop-enter absolute right-0 top-[calc(100%+8px)] z-50 w-[340px] overflow-hidden rounded-2xl bg-[#1a1c22] shadow-[0_22px_56px_rgba(0,0,0,0.72)] ring-1 ring-white/[0.1]"
    >
      <div class="flex items-center justify-between border-b border-white/[0.06] px-3.5 py-2.5">
        <div>
          <div class="text-[12.5px] font-semibold text-[#eceef2]">{t("Bildirimler")}</div>
          <div class="text-[10.5px] text-[#787d89]">{t("Listelerin, takipçilerin ve yeni çıkanlar")}</div>
        </div>
        <button
          type="button"
          disabled={notificationsStore.loading}
          onclick={() => void load(true)}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-[#8e939f] transition-colors hover:bg-white/[0.08] hover:text-white disabled:opacity-40"
          title={t("Yenile")}
          aria-label={t("Bildirimleri yenile")}
        >
          <Icon name="refresh" size={12} class={notificationsStore.loading ? "animate-spin" : ""} />
        </button>
      </div>

      {#if update}
        <div class="flex items-center justify-between gap-3 border-b border-white/[0.06] px-3.5 py-2.5">
          <div class="min-w-0">
            <div class="text-[12px] font-medium text-[#eceef2]">{t("Spox v{0} hazır", update.version)}</div>
            <div class="text-[10.5px] text-[#787d89]">{t("Uygulama güncellemesi")}</div>
          </div>
          <button
            type="button"
            onclick={() => {
              open = false;
              onInstallUpdate();
            }}
            class="shrink-0 rounded-lg bg-white/[0.08] px-2.5 py-1 text-[11px] font-medium text-[#5eead4] transition-colors hover:bg-white/[0.1]"
          >
            {t("Güncelle")}
          </button>
        </div>
      {/if}

      {#if filters.length > 2}
        <div class="flex gap-1 px-3 pt-2.5 pb-1">
          {#each filters as [id, label] (id)}
            <button
              type="button"
              onclick={() => (filter = id)}
              aria-pressed={active === id}
              class="rounded-full px-2.5 py-1 text-[11px] transition-colors {active === id
                ? 'bg-white/[0.1] text-[#eceef2]'
                : 'text-[#8e939f] hover:bg-white/[0.05]'}"
            >
              {label}
            </button>
          {/each}
        </div>
      {/if}

      <div class="no-scrollbar max-h-96 overflow-y-auto p-1.5">
        {#if notificationsStore.error}
          <div class="px-4 {shown.length ? 'py-2' : 'py-7'} text-center text-xs text-[#8e939f]">
            <p>{t("Yenilikler alınamadı: {0}", notificationsStore.error)}</p>
            <button
              type="button"
              disabled={notificationsStore.loading}
              onclick={() => void load(true)}
              class="mt-2.5 rounded-xl bg-white/[0.06] px-3.5 py-1.5 text-[11.5px] text-[#eceef2] transition-colors hover:bg-white/[0.1] disabled:opacity-50"
            >
              {t("Tekrar Dene")}
            </button>
          </div>
        {:else if shown.length === 0}
          <div class="px-5 py-8 text-center text-xs text-[#787d89]">
            {notificationsStore.loading
              ? t("Bildirimler yükleniyor...")
              : t("Şu an yeni bir şey yok. Listelerine eklenenler, yeni takipçilerin ve takip ettiğin sanatçıların yeni çıkanları burada görünür.")}
          </div>
        {/if}
        {#each shown as { id, item, news } (id)}
          {#if news}
            <button
              type="button"
              onclick={() => openNews(news)}
              class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.07]"
            >
              {#if news.imageUrl}
                <img
                  src={cachedCoverUrl(news.imageUrl, 44)}
                  alt=""
                  loading="lazy"
                  class="h-11 w-11 shrink-0 rounded-full bg-white/[0.05] object-cover"
                />
              {:else}
                <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-white/[0.05] text-[#6d727e]">
                  <Icon name={news.username ? "user" : "users"} size={16} />
                </div>
              {/if}
              <div class="min-w-0 flex-1">
                <div class="line-clamp-2 text-[12px] leading-snug text-[#b7bcc6]">
                  <span class="font-medium text-[#eceef2]">{newsName(news)}</span>
                  {newsText(news)}
                </div>
                <div class="mt-0.5 text-[10.5px] text-[#787d89]">{formatDate(localDay(news.atMs))}</div>
              </div>
              {#if unseenOnOpen.has(id)}
                <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-[#38d9e8]" title={t("Yeni")}></span>
              {/if}
            </button>
          {:else if item}
          <button
            type="button"
            onclick={() => openItem(item)}
            class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.07]"
          >
            {#if item.imageUrl}
              <img
                src={cachedCoverUrl(item.imageUrl, 44)}
                alt=""
                loading="lazy"
                class="h-11 w-11 shrink-0 rounded-lg bg-white/[0.05] object-cover"
              />
            {:else}
              <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                <Icon name={isEpisode(item) ? "podcast" : "disc"} size={16} />
              </div>
            {/if}
            <div class="min-w-0 flex-1">
              <div class="truncate text-[12.5px] font-medium text-[#eceef2]">{item.title}</div>
              <div class="truncate text-[11px] text-[#8e939f]">{item.subtitle}</div>
              <div class="mt-0.5 truncate text-[10.5px] text-[#787d89]">
                {item.kind}{item.releaseDate ? ` • ${formatDate(item.releaseDate)}` : ""}
              </div>
            </div>
            {#if unseenOnOpen.has(item.uri)}
              <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-[#38d9e8]" title={t("Yeni")}></span>
            {/if}
          </button>
          {/if}
        {/each}
      </div>
    </div>
  {/if}
</div>
