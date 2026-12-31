<script lang="ts">
  import { t } from "../i18n";
  import type { TrackItem } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { downloadsStore } from "../stores/downloads.svelte";
  import { look } from "../stores/look.svelte";
  import { playlistEdits } from "../stores/playlistEdits.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import BlockItems from "./BlockItems.svelte";
  import Icon from "./Icon.svelte";
  import PlayTimesItem from "./PlayTimesItem.svelte";

  interface Props {
    track: TrackItem;
    onClose: () => void;
    onCreatePlaylist: () => void;
  }

  let { track, onClose, onCreatePlaylist }: Props = $props();

  let showPlaylists = $state(false);
  let query = $state("");
  const downloaded = $derived(downloadsStore.isTrackDownloaded(track.id));
  const downloading = $derived(downloadsStore.isTrackDownloading(track.id));
  const playlists = $derived(
    spotifyStore.editablePlaylists.filter((p) => p.name.toLowerCase().includes(query.trim().toLowerCase()))
  );
</script>

<div
  class="fixed inset-0 z-50"
  role="presentation"
  onclick={onClose}
>
  <div
    class="fixed z-50 w-60 rounded-2xl bg-raised p-1.5 text-[12.5px] shadow-[0_18px_48px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08] {look.playerMenuAt(
      appState.playerPosition === 'bottom' ? 'start-4 bottom-[90px]' : 'start-4 top-[126px]'
    )}"
    role="menu"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.key === "Escape" && onClose()}
  >
    <div class="border-b border-white/[0.06] px-2.5 py-2">
      <div dir="auto" class="truncate text-xs font-medium text-ink">{track.name}</div>
      <div dir="auto" class="truncate text-[11px] text-muted">{track.artists.join(", ")}</div>
    </div>

    <div class="mt-1 space-y-0.5">
      <button
        type="button"
        disabled={downloading}
        onclick={() => {
          void downloadsStore.downloadTrack(track);
          onClose();
        }}
        class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-start transition-colors hover:bg-white/[0.07] disabled:opacity-50 {downloaded
          ? 'text-accent-soft'
          : 'text-soft'}"
      >
        <span class="flex items-center gap-2.5">
          <Icon name={downloaded ? "check" : "download"} size={13} />
          <span>
            {downloading ? t("İndiriliyor...") : downloaded ? t("İndirildi (Çevrimdışı)") : t("İndir (Önbelleğe Al)")}
          </span>
        </span>
      </button>

      <button
        type="button"
        onclick={() => (showPlaylists = !showPlaylists)}
        class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-start text-soft transition-colors hover:bg-white/[0.07]"
      >
        <span class="flex items-center gap-2.5">
          <Icon name="plus" size={13} />
          <span>{t("Listeye Ekle")}</span>
        </span>
        <Icon name={showPlaylists ? "chevron-down" : "chevron-right"} size={12} class="text-muted" />
      </button>

      {#if showPlaylists}
        <div class="rounded-xl bg-panel p-1.5">
          <input
            type="text"
            bind:value={query}
            placeholder={t("Liste ara...")}
            class="mb-1.5 w-full rounded-lg bg-page px-2 py-1 text-[11px] text-ink placeholder-faint outline-none ring-1 ring-white/[0.06] focus:ring-accent/45"
          />
          <div class="max-h-56 space-y-0.5 overflow-y-auto pe-0.5">
            {#each playlists as pl (pl.id)}
              <button
                type="button"
                onclick={() => {
                  void playlistEdits.addSongs(pl.id, pl.name, [track]);
                  onClose();
                }}
                class="flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-start text-[11.5px] text-dim hover:bg-white/[0.07] hover:text-white"
              >
                <span dir="auto" class="min-w-0 flex-1 truncate">{pl.name}</span>
              {#if downloadsStore.isPlaylistFullyDownloaded(pl.id)}
                <span
                  class="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-accent/15 text-accent-soft"
                  title={t("Tamamı indirildi")}
                >
                  <Icon name="check" size={9} />
                </span>
              {/if}
                {#if pl.collaborative}
                  <span class="shrink-0 text-[9.5px] text-accent-soft">{t("Ortak")}</span>
                {/if}
              </button>
            {/each}
            {#if playlists.length === 0}
              <div class="px-2 py-2 text-center text-[11px] text-muted">{t("Liste bulunamadı")}</div>
            {/if}
          </div>
          <button
            type="button"
            onclick={() => {
              onClose();
              onCreatePlaylist();
            }}
            class="mt-1 flex w-full items-center gap-2 border-t border-white/[0.06] px-2 pt-1.5 pb-0.5 text-start text-[11.5px] font-medium text-accent-soft hover:text-white"
          >
            <Icon name="plus" size={11} />
            <span>{t("Yeni Liste Oluştur")}</span>
          </button>
        </div>
      {/if}

      <button
        type="button"
        onclick={() => {
          void spotifyStore.copyShareLink(`https://open.spotify.com/track/${track.id}`, t("Parça"));
          onClose();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft transition-colors hover:bg-white/[0.07]"
      >
        <Icon name="link" size={13} />
        <span>{t("Bağlantıyı Kopyala")}</span>
      </button>

      <button
        type="button"
        onclick={() => {
          void spotifyStore.enqueueTracks([track]);
          onClose();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft transition-colors hover:bg-white/[0.07]"
      >
        <Icon name="queue" size={13} />
        <span>{t("Sıraya Ekle")}</span>
      </button>

      <PlayTimesItem
        {track}
        onDone={onClose}
      />

      <button
        type="button"
        onclick={() => {
          void spotifyStore.startRadioForSeed(track.uri, track.name);
          onClose();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft transition-colors hover:bg-white/[0.07]"
      >
        <Icon name="podcast" size={13} />
        <span>{t("Şarkı Radyosuna Git")}</span>
      </button>

      <BlockItems {track} onDone={onClose} />

      <div class="my-1 h-px bg-white/[0.06]"></div>

      <button
        type="button"
        onclick={() => {
          look.toggle("lyrics");
          onClose();
        }}
        class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-dim transition-colors hover:bg-white/[0.07] hover:text-white"
      >
        <Icon name="lyrics" size={13} />
        <span>{t("Şarkı Sözleri")}</span>
      </button>

      {#if track.albumUri}
        <button
          type="button"
          onclick={() => {
            if (track.albumUri) {
              tabsStore.openAlbumTab({ uri: track.albumUri, name: track.albumName });
            }
            onClose();
          }}
          class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-dim transition-colors hover:bg-white/[0.07] hover:text-white"
        >
          <Icon name="disc" size={13} />
          <span>{t("Albüme Git")}</span>
        </button>
      {/if}
    </div>
  </div>
</div>
