<script module lang="ts">
  import { itemMenu } from "../itemMenu.svelte";
  import { errorMessage } from "../errorMessage";
  import type { AlbumDetail } from "../ipc/commands";

  const albumMemCache = new Map<string, AlbumDetail>();
  function putAlbumCache(id: string, detail: AlbumDetail) {
    if (albumMemCache.size >= 25) {
      const firstKey = albumMemCache.keys().next().value;
      if (firstKey) albumMemCache.delete(firstKey);
    }
    albumMemCache.set(id, detail);
  }
</script>

<script lang="ts">
  import { t } from "../i18n";
  import { untrack } from "svelte";
  import { getAlbumDetail, setAlbumSaved } from "../ipc/commands";
  import { downloadsStore } from "../stores/downloads.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import TrackList from "./TrackList.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    albumId: string;
  }

  let { albumId }: Props = $props();

  let album = $state<AlbumDetail | null>(null);
  let loading = $state(true);
  let errorText = $state<string | null>(null);
  let loadedId = $state<string | null>(null);
  let loadedWithEngine = $state(false);
  let reqSeq = 0;
  const engineRunning = $derived(Boolean(spotifyStore.localEngine?.running));

  const totalDurationLabel = $derived.by(() => {
    if (!album) return "";
    const totalMins = Math.round(
      album.tracks.reduce((sum, t) => sum + t.durationMs, 0) / 60000
    );
    if (totalMins < 60) return t("{0} dk", totalMins);
    const hrs = Math.floor(totalMins / 60);
    const mins = totalMins % 60;
    return t("{0} sa {1} dk", hrs, mins);
  });

  async function load(id: string, force = false) {
    const seq = ++reqSeq;
    const cached = !force ? albumMemCache.get(id) : undefined;
    if (cached) {
      album = cached;
      loadedId = id;
      loadedWithEngine = true;
      loading = false;
      errorText = null;
      return;
    }
    if (loadedId !== id) {
      album = null;
    }
    loading = true;
    errorText = null;
    const withEngine = Boolean(spotifyStore.localEngine?.running);
    try {
      const res = await getAlbumDetail(id, force);
      putAlbumCache(id, res);
      if (seq === reqSeq && albumId === id) {
        album = res;
        loadedId = id;
        loadedWithEngine = withEngine;
      }
    } catch (err) {
      if (seq === reqSeq && albumId === id) {
        loadedId = id;
        loadedWithEngine = withEngine;
        errorText = errorMessage(err);
      }
    } finally {
      if (seq === reqSeq && albumId === id) {
        loading = false;
      }
    }
  }

  $effect(() => {
    const id = albumId;
    const ready = engineRunning;
    if (!id) return;
    untrack(() => {
      if (loadedId !== id || (!album && ready && !loadedWithEngine)) {
        void load(id, false);
      }
    });
  });

  let saved = $state(false);
  let scrolled = $state(false);
  let saveBusy = $state(false);

  async function toggleSaveAlbum() {
    if (!album || saveBusy) return;
    saveBusy = true;
    const next = !saved;
    saved = next;
    try {
      await setAlbumSaved(album.id, next);
      spotifyStore.showToast(next ? t("Albüm kitaplığa kaydedildi") : t("Albüm kitaplıktan kaldırıldı"));
    } catch (e) {
      saved = !next;
      spotifyStore.showToast(t("Albüm güncellenemedi: {0}", errorMessage(e)));
    } finally {
      saveBusy = false;
    }
  }

  function playAlbum(shuffled: boolean) {
    if (!album) return;
    return spotifyStore.playContext(album.uri, shuffled);
  }

  const albumDownloading = $derived(Boolean(album && downloadsStore.downloadingLists[album.id]));
</script>

{#if loading && !album}
  <div class="flex flex-1 items-center justify-center text-xs text-muted">
    {t("Albüm yükleniyor...")}
  </div>
{:else if errorText && !album}
  <div class="rounded-xl bg-amber-500/10 px-4 py-3 text-xs text-amber-200 ring-1 ring-amber-400/20">
    {errorText}
  </div>
{:else if album}
  <div class="flex min-h-0 flex-1 flex-col">
    <div class="spox-head {scrolled ? 'small' : ''} mb-5 flex shrink-0 flex-wrap items-end gap-5">
      <div class="spox-head-cover h-28 w-28 shrink-0">
        <PlaylistCover
          imageUrl={album.imageUrl}
          alt={album.name}
          sizeClass="h-full w-full"
          roundedClass="rounded-2xl"
          iconSize={28}
        />
      </div>

      <div class="spox-head-text min-w-0 flex-1">
        <div class="text-[11px] font-medium text-muted">{t("Albüm")}</div>
        <h1 dir="auto" class="mt-0.5 truncate text-2xl font-semibold tracking-tight text-ink">
          {album.name}
        </h1>
        <div class="mt-1 flex flex-wrap items-center gap-1.5 text-xs text-mid">
          {#each album.artists as a, idx (a.id)}
            <button
              type="button"
              onclick={() => tabsStore.openArtistTab(a)}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "artist", uri: a.uri, name: a.name })}
              class="font-medium text-soft hover:underline"
            >
              {a.name}
            </button>
            {#if idx < album.artists.length - 1}
              <span>,</span>
            {/if}
          {/each}
          {#if album.releaseDate}
            <span>• {album.releaseDate}</span>
          {/if}
          <span>{t("• {0} parça", album.tracks.length)}</span>
          {#if totalDurationLabel}
            <span>• {totalDurationLabel}</span>
          {/if}
        </div>

        <div class="mt-3.5 flex items-center gap-2">
          <button
            type="button"
            onclick={() => void playAlbum(false)}
            class="inline-flex items-center gap-2 rounded-xl bg-ink px-4 py-2 text-xs font-medium text-inverse transition-colors hover:bg-white"
          >
            <Icon name="play" size={13} />
            <span>{t("Oynat")}</span>
          </button>
          <button
            type="button"
            onclick={() => void playAlbum(true)}
            class="inline-flex items-center gap-2 rounded-xl bg-white/[0.06] px-3.5 py-2 text-xs text-soft transition-colors hover:bg-white/[0.1]"
          >
            <Icon name="shuffle" size={13} />
            <span>{t("Karıştır")}</span>
          </button>
          <button
            type="button"
            disabled={saveBusy}
            onclick={() => void toggleSaveAlbum()}
            class="inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-medium transition-colors disabled:opacity-50 {saved
              ? 'bg-accent/18 text-accent-soft ring-1 ring-accent/45'
              : 'bg-white/[0.06] text-soft hover:bg-white/[0.1]'}"
          >
            <Icon name={saved ? "heart-filled" : "heart"} size={13} />
            <span>{saved ? t("Kaydedildi") : t("Kitaplığa Kaydet")}</span>
          </button>
          <button
            type="button"
            onclick={() => {
              if (albumDownloading) downloadsStore.stopDownloads();
              else if (album) void downloadsStore.downloadTrackList(album.tracks, undefined, album.id);
            }}
            class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.06] px-3 py-2 text-xs text-soft transition-colors hover:bg-white/[0.1]"
            title={albumDownloading ? t("İndirmeyi durdur") : t("Albümü düşük güç önbelleğine indir")}
          >
            <Icon name={albumDownloading ? "close" : "download"} size={13} />
            <span>{albumDownloading ? t("Durdur") : t("İndir")}</span>
          </button>
          <button
            type="button"
            onclick={() =>
              album &&
              void spotifyStore.copyShareLink(
                `https://open.spotify.com/album/${album.id}`,
                t("Albüm")
              )}
            class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.06] px-3 py-2 text-xs text-soft transition-colors hover:bg-white/[0.1]"
          >
            <Icon name="link" size={13} />
            <span>{t("Paylaş")}</span>
          </button>
        </div>
      </div>
    </div>

    <TrackList tracks={album.tracks} contextUri={album.uri} showFilter={true} bind:scrolled />
  </div>
{/if}
