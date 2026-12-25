<script lang="ts">
  import {
    cachedCoverUrl,
    getNotifications,
    type NotificationItem,
  } from "../ipc/commands";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";

  let open = $state(false);
  let loading = $state(false);
  let items = $state<NotificationItem[]>([]);
  let loaded = $state(false);
  let rootEl = $state<HTMLDivElement | null>(null);

  async function load(force = false) {
    if (loading) return;
    loading = true;
    try {
      items = await getNotifications(force);
      loaded = true;
    } catch {
      loaded = true;
    } finally {
      loading = false;
    }
  }

  function toggle() {
    open = !open;
    if (open && !loaded) {
      void load(false);
    }
  }

  $effect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (rootEl && !rootEl.contains(e.target as Node)) {
        open = false;
      }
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
    title="Spotify Bildirimleri (Yeni Çıkanlar)"
    aria-label="Bildirimler"
  >
    <Icon name="bell" size={14} />
    {#if items.length > 0 && !open}
      <span class="absolute top-1.5 right-1.5 h-1.5 w-1.5 rounded-full bg-[#38d9e8]"></span>
    {/if}
  </button>

  {#if open}
    <div
      class="spox-pop-enter absolute right-0 top-[calc(100%+8px)] z-50 w-80 overflow-hidden rounded-2xl bg-[#1a1c22] shadow-[0_22px_56px_rgba(0,0,0,0.72)] ring-1 ring-white/[0.1]"
    >
      <div class="flex items-center justify-between border-b border-white/[0.06] px-3.5 py-2.5">
        <div>
          <div class="text-[12.5px] font-semibold text-[#eceef2]">Yenilikler</div>
          <div class="text-[10.5px] text-[#787d89]">Takip ettiğin & sık dinlediğin sanatçılar</div>
        </div>
        <button
          type="button"
          disabled={loading}
          onclick={() => void load(true)}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-[#8e939f] transition-colors hover:bg-white/[0.08] hover:text-white disabled:opacity-40"
          title="Yenile"
          aria-label="Bildirimleri yenile"
        >
          <Icon name="refresh" size={12} />
        </button>
      </div>

      <div class="no-scrollbar max-h-96 overflow-y-auto p-1.5">
        {#if loading && items.length === 0}
          <div class="py-8 text-center text-xs text-[#787d89]">Yeni çıkanlar yükleniyor...</div>
        {:else if items.length === 0}
          <div class="py-8 text-center text-xs text-[#787d89]">
            Henüz yeni bildirim bulunamadı.
          </div>
        {:else}
          {#each items as item (item.id)}
            <button
              type="button"
              onclick={() => {
                open = false;
                tabsStore.openAlbumTab({ uri: item.uri, name: item.title });
              }}
              class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.07]"
            >
              {#if item.imageUrl}
                <img
                  src={cachedCoverUrl(item.imageUrl, 44)}
                  alt={item.title}
                  loading="lazy"
                  class="h-11 w-11 shrink-0 rounded-lg bg-white/[0.05] object-cover"
                />
              {:else}
                <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                  <Icon name="disc" size={16} />
                </div>
              {/if}
              <div class="min-w-0 flex-1">
                <div class="truncate text-[12.5px] font-medium text-[#eceef2]">{item.title}</div>
                <div class="truncate text-[11px] text-[#8e939f]">{item.subtitle}</div>
                <div class="mt-0.5 flex items-center gap-1.5 text-[10px] text-[#6d727e]">
                  <span class="capitalize">{item.kind}</span>
                  {#if item.releaseDate}
                    <span>•</span>
                    <span>{item.releaseDate}</span>
                  {/if}
                </div>
              </div>
            </button>
          {/each}
        {/if}
      </div>
    </div>
  {/if}
</div>
