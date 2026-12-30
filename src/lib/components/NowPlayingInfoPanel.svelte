<script module lang="ts">
  import type { AlbumDetail } from "../ipc/commands";
  const albumCache = new Map<string, AlbumDetail>();
  const MAX_ALBUM_CACHE = 60;
</script>

<script lang="ts">
  import { t } from "../i18n";
  import { songTime } from "../format";
  import { untrack } from "svelte";
  import {
    cachedCoverUrl,
    getAlbumDetail,
  } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import Icon from "./Icon.svelte";

  /** In a low and wide place the words stand next to the cover. */
  let { strip = false }: { strip?: boolean } = $props();
  const plain = $derived(strip || look.views.info === "cover");

  let albumDetail = $state<AlbumDetail | null>(null);
  let albumLoading = $state(false);
  let lastAlbumId = $state<string | null>(null);
  let ecoOverride = $state(false);

  const ecoPaused = $derived(appState.ecoMode && appState.ecoMinimalPanels && !ecoOverride);

  $effect(() => {
    if (!appState.ecoMode) ecoOverride = false;
  });

  const track = $derived(spotifyStore.playback?.track ?? null);
  const albumId = $derived.by(() => {
    const uri = track?.albumUri;
    if (!uri) return null;
    const parts = uri.split(":");
    return parts[parts.length - 1] || null;
  });
  const isLiked = $derived(track ? spotifyStore.isTrackLiked(track.id) : false);
  const activeDevice = $derived(spotifyStore.playback?.device ?? null);
  const isLocal = $derived(
    Boolean(spotifyStore.localEngine?.running) &&
      (!activeDevice || activeDevice.id === "local-spox")
  );
  const nextUpTrack = $derived.by(() => {
    const currentUri = track?.uri;
    if (!currentUri) return null;
    if (albumDetail && albumDetail.tracks.length > 0) {
      const idx = albumDetail.tracks.findIndex((t) => t.uri === currentUri);
      if (idx >= 0 && albumDetail.tracks[idx + 1]) {
        return albumDetail.tracks[idx + 1];
      }
    }
    const activeTab = tabsStore.activeTab;
    const pool =
      activeTab?.kind === "playlist" && activeTab.playlistId
        ? (spotifyStore.playlistTracks[activeTab.playlistId] ?? [])
        : activeTab?.kind === "liked"
          ? spotifyStore.likedTracks
          : [];
    const idx = pool.findIndex((t) => t.uri === currentUri);
    return idx >= 0 ? (pool[idx + 1] ?? null) : null;
  });

  $effect(() => {
    const id = albumId;
    if (ecoPaused || plain || !id) {
      untrack(() => {
        if (!id) {
          lastAlbumId = null;
          albumDetail = null;
        }
        albumLoading = false;
      });
      return;
    }

    untrack(() => {
      if (id === lastAlbumId) return;
      lastAlbumId = id;
      const cached = albumCache.get(id);
      if (cached) {
        albumDetail = cached;
        albumLoading = false;
        return;
      }

      albumLoading = true;
      albumDetail = null;
      void getAlbumDetail(id)
        .then((detail) => {
          if (albumCache.size >= MAX_ALBUM_CACHE) {
          const oldest = albumCache.keys().next().value;
          if (oldest) albumCache.delete(oldest);
        }
        albumCache.set(id, detail);
          if (lastAlbumId === id) {
            albumDetail = detail;
          }
        })
        .catch(() => {
          if (lastAlbumId === id) {
            albumDetail = null;
          }
        })
        .finally(() => {
          if (lastAlbumId === id) {
            albumLoading = false;
          }
        });
    });
  });

</script>

{#if ecoPaused}
  <div class="flex flex-1 flex-col items-center justify-center gap-3 px-4 text-center">
    <div class="flex h-11 w-11 items-center justify-center rounded-2xl bg-accent/12 text-accent">
      <Icon name="leaf" size={20} />
    </div>
    <div class="text-xs font-medium text-ink">{t("Sade Eco Modu Aktif")}</div>
    <p class="text-[11px] leading-relaxed text-muted">
      {t("Albüm detayları ve yüksek çözünürlüklü kapak bellek tasarrufu için duraklatıldı.")}
    </p>
    <div class="mt-1 flex flex-wrap items-center justify-center gap-2">
      <button
        type="button"
        onclick={() => look.show("queue")}
        class="rounded-xl bg-accent/15 px-3 py-1.5 text-[11px] font-medium text-accent transition-colors hover:bg-accent/25"
      >
        {t("Sırayı Göster")}
      </button>
      <button
        type="button"
        onclick={() => (ecoOverride = true)}
        class="rounded-xl bg-white/[0.05] px-3 py-1.5 text-[11px] text-mid transition-colors hover:bg-white/[0.1] hover:text-white"
      >
        {t("Yine de Yükle")}
      </button>
    </div>
  </div>
{:else if !track}
  <div class="flex flex-1 flex-col items-center justify-center gap-3 px-4 text-center">
    <div class="flex h-12 w-12 items-center justify-center rounded-2xl bg-white/[0.04] text-faint">
      <Icon name="disc" size={20} />
    </div>
    <p class="text-xs leading-relaxed text-muted">
      {t("Bir parça çaldığında kapak, albüm detayları ve sanatçı bilgileri burada görünür.")}
    </p>
  </div>
{:else if plain}
  <div class="flex min-h-0 flex-1 {strip ? 'items-center gap-5' : 'flex-col justify-center gap-5'}">
    {#key track.albumImageUrl}
      <button
        type="button"
        disabled={!track.albumUri}
        onclick={() => track.albumUri && tabsStore.openAlbumTab({ uri: track.albumUri, name: track.albumName })}
        title={track.albumUri ? t("Albümü aç") : track.albumName}
        class="spox-swap flex aspect-square items-center justify-center overflow-hidden rounded-2xl bg-white/[0.04] text-faint shadow-[0_18px_44px_rgba(0,0,0,0.3)] {strip
          ? 'h-full shrink-0'
          : 'min-h-0 w-full'}"
      >
        {#if track.albumImageUrl}
          <img src={cachedCoverUrl(track.albumImageUrl)} alt={track.albumName} class="h-full w-full object-cover" />
        {:else}
          <Icon name="music" size={40} />
        {/if}
      </button>
    {/key}
    <div class="flex min-w-0 shrink-0 items-center gap-3 {strip ? 'flex-1' : ''}">
      <div class="min-w-0 flex-1">
        <div dir="auto" class="truncate text-[19px] font-semibold tracking-tight text-ink" title={track.name}>{track.name}</div>
        <div dir="auto" class="mt-0.5 truncate text-[13px] text-mid">{track.artists.join(", ")}</div>
      </div>
      <button
        type="button"
        onclick={() => spotifyStore.toggleLikeTrack(track)}
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl transition-[background-color,color,transform] hover:bg-white/[0.07] active:scale-90 {isLiked
          ? 'text-ok'
          : 'text-mid hover:text-ink'}"
        title={isLiked ? t("Beğenilenlerden çıkar") : t("Beğen")}
        aria-label={t("Parçayı beğen")}
      >
        <Icon name={isLiked ? "heart-filled" : "heart"} size={17} />
      </button>
    </div>
  </div>
{:else}
  <div class="spox-page-scroll no-scrollbar min-h-0 flex-1 space-y-4 overflow-x-hidden overflow-y-auto">
    <!-- Large Album Cover -->
    <button
      type="button"
      onclick={() => {
        if (track.albumUri) {
          tabsStore.openAlbumTab({ uri: track.albumUri, name: track.albumName });
        }
      }}
      class="group relative block aspect-square w-full overflow-hidden rounded-2xl bg-white/[0.04] shadow-lg"
      title={track.albumUri ? t("Albümü aç") : track.albumName}
    >
      {#if track.albumImageUrl}
        <img
          src={cachedCoverUrl(track.albumImageUrl)}
          alt={track.albumName}
          class="h-full w-full object-cover transition-transform duration-300 group-hover:scale-[1.02]"
        />
      {:else}
        <div class="flex h-full w-full items-center justify-center text-faint">
          <Icon name="music" size={40} />
        </div>
      {/if}
    </button>

    <!-- Track Title + Like -->
    <div class="flex items-start justify-between gap-2">
      <div class="min-w-0 flex-1">
        <div dir="auto" class="truncate text-base font-semibold tracking-tight text-ink">
          {track.name}
        </div>
        <div class="mt-0.5 flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-xs text-mid">
          {#each track.artists as artist, i (artist + i)}
            {@const artistUri = track.artistUris?.[i]}
            {#if i > 0}<span class="opacity-50">,</span>{/if}
            {#if artistUri}
              <button
                type="button"
                onclick={() => tabsStore.openArtistTab({ uri: artistUri, name: artist })}
                class="hover:text-ink hover:underline"
              >
                {artist}
              </button>
            {:else}
              <span>{artist}</span>
            {/if}
          {/each}
        </div>
      </div>

      <button
        type="button"
        onclick={() => spotifyStore.toggleLikeTrack(track)}
        class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl transition-colors hover:bg-white/[0.07] {isLiked
          ? 'text-ok'
          : 'text-mid hover:text-ink'}"
        title={isLiked ? t("Beğenilenlerden çıkar") : t("Beğen")}
        aria-label={t("Parçayı beğen")}
      >
        <Icon name={isLiked ? "heart-filled" : "heart"} size={16} />
      </button>
    </div>

    <!-- Quick Actions -->
    <div class="grid grid-cols-2 gap-2">
      <button
        type="button"
        onclick={() => tabsStore.openTab({ id: "lyrics", title: t("Şarkı Sözleri"), kind: "lyrics" })}
        class="flex items-center justify-center gap-1.5 rounded-xl bg-white/[0.06] px-3 py-2 text-xs font-medium text-ink transition-colors hover:bg-white/[0.11]"
      >
        <Icon name="lyrics" size={14} />
        <span>{t("Sözleri Aç")}</span>
      </button>
      <button
        type="button"
        disabled={!track.albumUri}
        onclick={() => {
          if (track.albumUri) {
            tabsStore.openAlbumTab({ uri: track.albumUri, name: track.albumName });
          }
        }}
        class="flex items-center justify-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-2 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white disabled:opacity-40"
      >
        <Icon name="disc" size={14} />
        <span>{t("Albüme Git")}</span>
      </button>
      <AddToPlaylistMenu
        tracks={[track]}
        position="down"
        triggerClass="flex w-full items-center justify-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-2 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
        triggerLabel={t("Listeye Ekle")}
      />
      <button
        type="button"
        onclick={() =>
          void spotifyStore.copyShareLink(
            `https://open.spotify.com/track/${track.id}`,
            t("Parça")
          )}
        class="flex items-center justify-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-2 text-xs text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
      >
        <Icon name="link" size={13} />
        <span>{t("Paylaş")}</span>
      </button>
    </div>

    <!-- Album Info Card -->
    <div class="rounded-2xl bg-white/[0.03] p-3.5 ring-1 ring-white/[0.05]">
      <div class="mb-2 text-[11px] font-medium text-muted">{t("Albüm Bilgisi")}</div>
      <div class="text-[13px] font-medium text-ink">{track.albumName || t("Bilinmeyen Albüm")}</div>

      <div class="mt-2.5 grid grid-cols-2 gap-y-2 text-[11.5px]">
        <div>
          <div class="text-faint">{t("Süre")}</div>
          <div class="mt-0.5 tabular-nums text-dim">{songTime(track.durationMs)}</div>
        </div>
        {#if albumDetail?.releaseDate}
          <div>
            <div class="text-faint">{t("Yayın Tarihi")}</div>
            <div class="mt-0.5 tabular-nums text-dim">{albumDetail.releaseDate}</div>
          </div>
        {/if}
        {#if albumDetail && albumDetail.tracks.length > 0}
          <div>
            <div class="text-faint">{t("Toplam Parça")}</div>
            <div class="mt-0.5 text-dim">{t("{0} parça", albumDetail.tracks.length)}</div>
          </div>
        {/if}
        <div>
          <div class="text-faint">{t("Ses Çıkışı")}</div>
          <div dir="auto" class="mt-0.5 truncate text-dim">
            {isLocal
              ? `Spox • ${spotifyStore.localEngine?.bitrateKbps ?? 320} kbps`
              : [activeDevice?.name ?? "Spotify Connect", spotifyStore.soloistQuality].filter(Boolean).join(" • ")}
          </div>
        </div>
        {#if albumDetail?.label}
          <div class="col-span-2">
            <div class="text-faint">{t("Plak Şirketi")}</div>
            <div dir="auto" class="mt-0.5 truncate text-dim">{albumDetail.label}</div>
          </div>
        {/if}
      </div>

      {#if albumLoading}
        <div class="mt-2 text-[11px] text-faint">{t("Albüm detayları alınıyor...")}</div>
      {/if}
    </div>

    <!-- Next in Queue Preview -->
    {#if nextUpTrack}
      <button
        type="button"
        onclick={() => look.show("queue")}
        class="w-full rounded-2xl bg-white/[0.03] p-3 text-start ring-1 ring-white/[0.05] transition-colors hover:bg-white/[0.06]"
      >
        <div class="mb-2 flex items-center justify-between text-[11px] font-medium text-muted">
          <span>{t("Sıradaki Parça")}</span>
          <span class="text-mid">{t("Sırayı Aç →")}</span>
        </div>
        <div class="flex items-center gap-2.5">
          {#if nextUpTrack.albumImageUrl}
            <img
              src={cachedCoverUrl(nextUpTrack.albumImageUrl, 36)}
              alt={nextUpTrack.albumName}
              class="h-9 w-9 shrink-0 rounded-lg object-cover"
            />
          {:else}
            <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-faint">
              <Icon name="music" size={14} />
            </div>
          {/if}
          <div class="min-w-0 flex-1">
            <div dir="auto" class="truncate text-[12.5px] font-medium text-ink">{nextUpTrack.name}</div>
            <div dir="auto" class="truncate text-[11px] text-mid">{nextUpTrack.artists.join(", ")}</div>
          </div>
        </div>
      </button>
    {/if}
  </div>
{/if}
