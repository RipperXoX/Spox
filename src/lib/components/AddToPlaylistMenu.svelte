<script lang="ts">
  import { spotifyStore } from "../stores/spotify.svelte";
  import type { TrackItem } from "../ipc/commands";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    track: TrackItem;
    position?: "up" | "down";
    onCreatePlaylist?: () => void;
    triggerClass?: string;
    triggerLabel?: string;
  }

  let {
    track,
    position = "up",
    onCreatePlaylist,
    triggerClass = "",
    triggerLabel = "",
  }: Props = $props();

  let open = $state(false);
  let query = $state("");
  let rootEl = $state<HTMLDivElement | null>(null);

  const ownedPlaylists = $derived.by(() => {
    const user = spotifyStore.user;
    if (!user) return [];
    const q = query.trim().toLowerCase();
    return spotifyStore.playlists.filter((p) => {
      const owned =
        !p.ownerName || p.ownerName === user.id || p.ownerName === user.displayName;
      if (!owned) return false;
      return !q || p.name.toLowerCase().includes(q);
    });
  });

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

  async function pickPlaylist(playlistId: string, playlistName: string) {
    open = false;
    query = "";
    await spotifyStore.addToPlaylist(playlistId, playlistName, track);
  }
</script>

<div bind:this={rootEl} class="relative inline-flex">
  <button
    type="button"
    onclick={() => {
      open = !open;
      if (open) query = "";
    }}
    class={triggerClass ||
      "flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-[#7d828e] transition-all duration-150 hover:bg-white/[0.06] hover:text-[#eceef2] active:scale-90"}
    title="Çalma listesine ekle"
    aria-label="Çalma listesine ekle"
  >
    <Icon name="list-plus" size={14} />
    {#if triggerLabel}
      <span>{triggerLabel}</span>
    {/if}
  </button>

  {#if open}
    <div
      class="spox-pop-enter absolute {position === 'up'
        ? 'bottom-[calc(100%+10px)] left-0'
        : 'top-[calc(100%+8px)] right-0'} z-50 w-64 rounded-2xl bg-[#1a1c22] p-2.5 shadow-[0_20px_52px_rgba(0,0,0,0.68)] ring-1 ring-white/[0.1]"
    >
      <div class="mb-2 flex items-center justify-between px-1">
        <span class="text-[11.5px] font-medium text-[#eceef2]">Listeye Ekle</span>
        <button
          type="button"
          onclick={() => (open = false)}
          class="flex h-5 w-5 items-center justify-center rounded-md text-[#7c818d] hover:bg-white/[0.08] hover:text-white"
          aria-label="Kapat"
        >
          <Icon name="close" size={11} />
        </button>
      </div>

      <input
        type="text"
        bind:value={query}
        placeholder="Liste ara..."
        class="mb-2 h-7 w-full rounded-lg bg-[#111214] px-2.5 text-[11.5px] text-[#eceef2] placeholder-[#686d79] ring-1 ring-white/[0.07] outline-none focus:ring-white/[0.2]"
      />

      <div class="no-scrollbar max-h-52 space-y-0.5 overflow-y-auto">
        {#if ownedPlaylists.length === 0}
          <div class="px-2 py-4 text-center text-[11px] text-[#787d89]">
            Eşleşen çalma listesi yok.
          </div>
        {:else}
          {#each ownedPlaylists as pl (pl.id)}
            <button
              type="button"
              onclick={() => void pickPlaylist(pl.id, pl.name)}
              class="flex w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition-colors hover:bg-white/[0.08]"
            >
              <PlaylistCover
                imageUrl={pl.imageUrl}
                mosaicUrls={pl.mosaicUrls}
                alt={pl.name}
                sizeClass="h-7 w-7 shrink-0"
                roundedClass="rounded-md"
                iconSize={12}
              />
              <div class="min-w-0 flex-1">
                <div class="truncate text-[12px] font-medium text-[#eceef2]">{pl.name}</div>
                <div class="text-[10px] text-[#787d89]">{pl.trackCount} parça</div>
              </div>
              <Icon name="plus" size={12} class="shrink-0 text-[#7c818d]" />
            </button>
          {/each}
        {/if}
      </div>

      {#if onCreatePlaylist}
        <div class="mt-2 border-t border-white/[0.06] pt-2">
          <button
            type="button"
            onclick={() => {
              open = false;
              onCreatePlaylist();
            }}
            class="flex w-full items-center justify-center gap-1.5 rounded-xl bg-white/[0.06] py-1.5 text-[11.5px] font-medium text-[#eceef2] transition-colors hover:bg-white/[0.11]"
          >
            <Icon name="plus" size={12} />
            <span>Yeni Liste Oluştur</span>
          </button>
        </div>
      {/if}
    </div>
  {/if}
</div>
