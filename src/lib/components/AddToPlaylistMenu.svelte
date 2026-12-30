<script lang="ts">
  import { t } from "../i18n";
  import { playlistEdits } from "../stores/playlistEdits.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import type { TrackItem } from "../ipc/commands";
  import { portal } from "../portal";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    tracks: TrackItem[];
    position?: "up" | "down";
    onCreatePlaylist?: () => void;
    triggerClass?: string;
    triggerLabel?: string;
    labelClass?: string;
  }

  let {
    tracks,
    position = "up",
    onCreatePlaylist,
    triggerClass = "",
    triggerLabel = "",
    labelClass = "",
  }: Props = $props();

  let open = $state(false);
  let query = $state("");
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let popEl = $state<HTMLDivElement | null>(null);
  let popLeft = $state(16);
  let popTop = $state(16);

  const ownedPlaylists = $derived(
    spotifyStore.editablePlaylists.filter((p) =>
      p.name.toLowerCase().includes(query.trim().toLowerCase())
    )
  );

  function computePosition() {
    if (!triggerEl) return;
    const rect = triggerEl.getBoundingClientRect();
    const popW = 256;
    const popH = 310;
    const pad = 12;

    let left = rect.left;
    if (left + popW > window.innerWidth - pad) {
      left = Math.max(pad, rect.right - popW);
    }
    if (left < pad) left = pad;

    let top = position === "up" ? rect.top - popH - 8 : rect.bottom + 8;
    if (top < pad) {
      top = Math.min(window.innerHeight - popH - pad, rect.bottom + 8);
    }
    if (top + popH > window.innerHeight - pad) {
      top = Math.max(pad, rect.top - popH - 8);
    }

    popLeft = Math.round(left);
    popTop = Math.round(top);
  }

  function toggleMenu(e: MouseEvent) {
    e.stopPropagation();
    open = !open;
    if (open) {
      query = "";
      computePosition();
    }
  }

  $effect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (
        triggerEl &&
        !triggerEl.contains(target) &&
        (!popEl || !popEl.contains(target))
      ) {
        open = false;
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") open = false;
    };
    const onResize = () => computePosition();
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("resize", onResize);
    };
  });

  async function pickPlaylist(playlistId: string, playlistName: string) {
    open = false;
    query = "";
    await playlistEdits.addSongs(playlistId, playlistName, tracks);
  }
</script>

<button
  bind:this={triggerEl}
  type="button"
  onclick={toggleMenu}
  class={triggerClass ||
    "flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-muted transition-all duration-150 hover:bg-white/[0.06] hover:text-ink active:scale-90"}
  title={t("Çalma listesine ekle")}
  aria-label={t("Çalma listesine ekle")}
>
  <Icon name="list-plus" size={14} />
  {#if triggerLabel}
    <span class={labelClass}>{triggerLabel}</span>
  {/if}
</button>

{#if open}
  <div
    bind:this={popEl}
    use:portal
    role="dialog"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.key === "Escape" && (open = false)}
    style="left: {popLeft}px; top: {popTop}px;"
    class="spox-pop-enter fixed z-50 w-64 rounded-2xl bg-raised p-2.5 shadow-[0_20px_56px_rgba(0,0,0,0.78)] ring-1 ring-white/[0.12]"
  >
    <div class="mb-2 flex items-center justify-between px-1">
      <span class="text-[11.5px] font-medium text-ink">{t("Listeye Ekle")}</span>
      <button
        type="button"
        onclick={() => (open = false)}
        class="flex h-5 w-5 items-center justify-center rounded-md text-muted hover:bg-white/[0.08] hover:text-white"
        aria-label={t("Kapat")}
      >
        <Icon name="close" size={11} />
      </button>
    </div>

    <input
      type="text"
      bind:value={query}
      placeholder={t("Liste ara...")}
      class="mb-2 h-7 w-full rounded-lg bg-page px-2.5 text-[11.5px] text-ink placeholder-faint ring-1 ring-white/[0.07] outline-none focus:ring-white/[0.2]"
    />

    <div class="no-scrollbar max-h-52 space-y-0.5 overflow-y-auto">
      {#if ownedPlaylists.length === 0}
        <div class="px-2 py-4 text-center text-[11px] text-muted">
          {t("Eşleşen çalma listesi yok.")}
        </div>
      {:else}
        {#each ownedPlaylists as pl (pl.id)}
          <button
            type="button"
            onclick={() => void pickPlaylist(pl.id, pl.name)}
            class="flex w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-start transition-colors hover:bg-white/[0.08]"
          >
            <PlaylistCover
              playlistId={pl.id} imageUrl={pl.imageUrl}
              mosaicUrls={pl.mosaicUrls}
              alt={pl.name}
              sizeClass="h-7 w-7 shrink-0"
              roundedClass="rounded-md"
              iconSize={12}
            />
            <div class="min-w-0 flex-1">
              <div dir="auto" class="truncate text-[12px] font-medium text-ink">{pl.name}</div>
              <div class="text-[10px] text-muted">{t("{0} parça", pl.trackCount)}</div>
            </div>
            <Icon name="plus" size={12} class="shrink-0 text-muted" />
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
          class="flex w-full items-center justify-center gap-1.5 rounded-xl bg-white/[0.06] py-1.5 text-[11.5px] font-medium text-ink transition-colors hover:bg-white/[0.11]"
        >
          <Icon name="plus" size={12} />
          <span>{t("Yeni Liste Oluştur")}</span>
        </button>
      </div>
    {/if}
  </div>
{/if}
