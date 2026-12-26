<script lang="ts">
  import { cachedCoverUrl, type NotificationItem, type UpdateInfo } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { notificationsStore } from "../stores/notifications.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    update: UpdateInfo | null;
    onInstallUpdate: () => void;
  }

  let { update, onInstallUpdate }: Props = $props();

  type Filter = "all" | "music" | "podcasts";

  let open = $state(false);
  let filter = $state<Filter>("all");
  /// Marks of the list on screen. They stay until it is closed, although opening counts as seen.
  let unseenOnOpen = $state<Set<string>>(new Set());
  let rootEl = $state<HTMLDivElement | null>(null);

  const unseen = $derived(notificationsStore.unseenCount + (update ? 1 : 0));
  const hasBoth = $derived(
    notificationsStore.items.some(isEpisode) && notificationsStore.items.some((i) => !isEpisode(i))
  );
  const shown = $derived(
    !hasBoth || filter === "all"
      ? notificationsStore.items
      : notificationsStore.items.filter((i) => isEpisode(i) === (filter === "podcasts"))
  );

  function isEpisode(item: NotificationItem): boolean {
    return item.uri.startsWith("spotify:episode:");
  }

  function showAll() {
    unseenOnOpen = new Set([
      ...unseenOnOpen,
      ...notificationsStore.items.filter((i) => notificationsStore.isUnseen(i)).map((i) => i.uri),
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
    tabsStore.openTab({ id: "podcasts", title: "Podcastler", kind: "podcasts" });
  }

  /** `date` may be only a year or a month. */
  function formatDate(date: string): string {
    const [year, month, day] = date.split("-").map(Number);
    if (!month) return date;
    const at = new Date(year, month - 1, day || 1);
    if (!day) return at.toLocaleDateString("tr-TR", { month: "long", year: "numeric" });
    const today = new Date();
    const days = Math.round(
      (new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime() - at.getTime()) /
        86_400_000
    );
    if (days === 0) return "Bugün";
    if (days === 1) return "Dün";
    if (days > 1 && days < 7) return `${days} gün önce`;
    const sameYear = year === today.getFullYear();
    return at.toLocaleDateString("tr-TR", {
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
    title="Yenilikler"
    aria-label={unseen > 0 ? `Yenilikler, ${unseen} yeni` : "Yenilikler"}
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
          <div class="text-[12.5px] font-semibold text-[#eceef2]">Yenilikler</div>
          <div class="text-[10.5px] text-[#787d89]">Takip ettiğin sanatçılar ve podcastler</div>
        </div>
        <button
          type="button"
          disabled={notificationsStore.loading}
          onclick={() => void load(true)}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-[#8e939f] transition-colors hover:bg-white/[0.08] hover:text-white disabled:opacity-40"
          title="Yenile"
          aria-label="Yenilikleri yenile"
        >
          <Icon name="refresh" size={12} class={notificationsStore.loading ? "animate-spin" : ""} />
        </button>
      </div>

      {#if update}
        <div class="flex items-center justify-between gap-3 border-b border-white/[0.06] px-3.5 py-2.5">
          <div class="min-w-0">
            <div class="text-[12px] font-medium text-[#eceef2]">Spox v{update.version} hazır</div>
            <div class="text-[10.5px] text-[#787d89]">Uygulama güncellemesi</div>
          </div>
          <button
            type="button"
            onclick={() => {
              open = false;
              onInstallUpdate();
            }}
            class="shrink-0 rounded-lg bg-white/[0.08] px-2.5 py-1 text-[11px] font-medium text-[#5eead4] transition-colors hover:bg-white/[0.1]"
          >
            Güncelle
          </button>
        </div>
      {/if}

      {#if hasBoth}
        <div class="flex gap-1 px-3 pt-2.5 pb-1">
          {#each [["all", "Tümü"], ["music", "Müzik"], ["podcasts", "Podcast"]] as [id, label] (id)}
            <button
              type="button"
              onclick={() => (filter = id as Filter)}
              aria-pressed={filter === id}
              class="rounded-full px-2.5 py-1 text-[11px] transition-colors {filter === id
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
            <p>Yenilikler alınamadı: {notificationsStore.error}</p>
            <button
              type="button"
              disabled={notificationsStore.loading}
              onclick={() => void load(true)}
              class="mt-2.5 rounded-xl bg-white/[0.06] px-3.5 py-1.5 text-[11.5px] text-[#eceef2] transition-colors hover:bg-white/[0.1] disabled:opacity-50"
            >
              Tekrar Dene
            </button>
          </div>
        {:else if shown.length === 0}
          <div class="px-5 py-8 text-center text-xs text-[#787d89]">
            {notificationsStore.loading
              ? "Yenilikler yükleniyor..."
              : "Şu an yeni bir şey yok. Sanatçı ve podcast takip ettikçe yeni çıkanlar burada görünür."}
          </div>
        {/if}
        {#each shown as item (item.uri)}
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
              <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-[#38d9e8]" title="Yeni"></span>
            {/if}
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>
