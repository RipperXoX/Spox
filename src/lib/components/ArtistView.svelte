<script module lang="ts">
  import { itemMenu } from "../itemMenu.svelte";
  import { errorMessage } from "../errorMessage";
  import type { ArtistDetail } from "../ipc/commands";

  const artistMemCache = new Map<string, ArtistDetail>();
  function putArtistCache(id: string, detail: ArtistDetail) {
    if (artistMemCache.size >= 25) {
      const firstKey = artistMemCache.keys().next().value;
      if (firstKey) artistMemCache.delete(firstKey);
    }
    artistMemCache.set(id, detail);
  }
</script>

<script lang="ts">
  import { t } from "../i18n";
  import { untrack } from "svelte";
  import {
    cachedCoverUrl,
    getArtistDetail,
    getArtistPlaylists,
    getLikedTracksOfArtist,
    setArtistFollowed,
    type PlaylistSummary,
    type TrackItem,
  } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import TrackList from "./TrackList.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import { blockedStore } from "../stores/blocked.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    artistId: string;
  }

  let { artistId }: Props = $props();

  let artist = $state<ArtistDetail | null>(null);
  let loading = $state(true);
  let errorText = $state<string | null>(null);
  let loadedId = $state<string | null>(null);
  let loadedWithEngine = $state(false);
  let reqSeq = 0;
  const engineRunning = $derived(Boolean(spotifyStore.localEngine?.running));

  async function load(id: string, force = false) {
    const seq = ++reqSeq;
    const cached = !force ? artistMemCache.get(id) : undefined;
    if (cached) {
      artist = cached;
      loadedId = id;
      loadedWithEngine = true;
      loading = false;
      errorText = null;
      return;
    }
    if (loadedId !== id) {
      artist = null;
    }
    loading = true;
    errorText = null;
    const withEngine = Boolean(spotifyStore.localEngine?.running);
    try {
      const res = await getArtistDetail(id, force);
      putArtistCache(id, res);
      if (seq === reqSeq && artistId === id) {
        artist = res;
        loadedId = id;
        loadedWithEngine = withEngine;
      }
    } catch (err) {
      if (seq === reqSeq && artistId === id) {
        loadedId = id;
        loadedWithEngine = withEngine;
        errorText = errorMessage(err);
      }
    } finally {
      if (seq === reqSeq && artistId === id) {
        loading = false;
      }
    }
  }

  $effect(() => {
    const id = artistId;
    const ready = engineRunning;
    if (!id) return;
    untrack(() => {
      if (loadedId !== id || (!artist && ready && !loadedWithEngine)) {
        void load(id, false);
      }
    });
  });

  // Not part of the page itself: it is there at once, and stays when one of these fails.
  let liked = $state.raw<TrackItem[]>([]);
  let playlists = $state.raw<PlaylistSummary[]>([]);

  $effect(() => {
    const id = artistId;
    if (!id || !engineRunning) return;
    void getLikedTracksOfArtist(id)
      .then((songs) => id === artistId && (liked = songs))
      .catch(() => {});
    void getArtistPlaylists(id)
      .then((lists) => id === artistId && (playlists = lists))
      .catch(() => {});
  });

  let following = $state(false);
  let followBusy = $state(false);

  async function toggleFollow() {
    if (!artist || followBusy) return;
    followBusy = true;
    const next = !following;
    following = next;
    try {
      await setArtistFollowed(artist.id, next);
      spotifyStore.showToast(next ? t("{0} takip ediliyor", artist.name) : t("{0} takipten çıkarıldı", artist.name));
    } catch (e) {
      following = !next;
      spotifyStore.showToast(t("Takip güncellenemedi: {0}", errorMessage(e)));
    } finally {
      followBusy = false;
    }
  }

  function playArtist(shuffled: boolean) {
    if (!artist) return;
    return spotifyStore.playContext(artist.uri, shuffled);
  }
</script>

{#if loading && !artist}
  <div class="flex flex-1 items-center justify-center text-xs text-muted">
    {t("Sanatçı yükleniyor...")}
  </div>
{:else if errorText && !artist}
  <div class="rounded-xl bg-amber-500/10 px-4 py-3 text-xs text-amber-200 ring-1 ring-amber-400/20">
    {errorText}
  </div>
{:else if artist}
  <div class="spox-page-scroll min-h-0 flex-1 space-y-7 overflow-y-auto">
    <div class="flex flex-wrap items-end gap-5">
      {#if artist.imageUrl}
        <img
          src={cachedCoverUrl(artist.imageUrl, 112)}
          alt={artist.name}
          class="h-28 w-28 shrink-0 rounded-full bg-white/[0.04] object-cover ring-1 ring-white/[0.08]"
        />
      {:else}
        <div class="flex h-28 w-28 shrink-0 items-center justify-center rounded-full bg-white/[0.05] text-faint">
          <Icon name="music" size={32} />
        </div>
      {/if}

      <div class="min-w-0 flex-1">
        <div class="text-[11px] font-medium text-muted">{t("Sanatçı")}</div>
        <h1 dir="auto" class="mt-0.5 truncate text-3xl font-semibold tracking-tight text-ink">
          {artist.name}
        </h1>

        <div class="mt-3.5 flex flex-wrap items-center gap-2">
          <button
            type="button"
            onclick={() => void playArtist(false)}
            class="inline-flex items-center gap-2 rounded-xl bg-ink px-4 py-2 text-xs font-medium text-inverse transition-colors hover:bg-white"
          >
            <Icon name="play" size={13} />
            <span>{t("Oynat")}</span>
          </button>
          <button
            type="button"
            onclick={() => void playArtist(true)}
            class="inline-flex items-center gap-2 rounded-xl bg-white/[0.06] px-3.5 py-2 text-xs text-soft transition-colors hover:bg-white/[0.1]"
          >
            <Icon name="shuffle" size={13} />
            <span>{t("Karıştır")}</span>
          </button>
          <button
            type="button"
            onclick={() => artist && void spotifyStore.startRadioForSeed(artist.uri, artist.name)}
            class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.06] px-3.5 py-2 text-xs text-soft transition-colors hover:bg-white/[0.1]"
            title={t("Bu sanatçıya benzer parçalardan oluşan radyo başlat")}
          >
            <Icon name="podcast" size={13} />
            <span>{t("Radyo")}</span>
          </button>
          <button
            type="button"
            disabled={followBusy}
            onclick={() => void toggleFollow()}
            class="inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-medium transition-colors disabled:opacity-50 {following
              ? 'bg-accent/18 text-accent-soft ring-1 ring-accent/45'
              : 'bg-white/[0.06] text-soft hover:bg-white/[0.1]'}"
          >
            <span>{following ? t("Takip Ediliyor") : t("Takip Et")}</span>
          </button>
          <button
            type="button"
            onclick={() =>
              artist &&
              void spotifyStore.copyShareLink(
                `https://open.spotify.com/artist/${artist.id}`,
                t("Sanatçı")
              )}
            class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.06] px-3 py-2 text-xs text-soft transition-colors hover:bg-white/[0.1]"
          >
            <Icon name="link" size={13} />
            <span>{t("Paylaş")}</span>
          </button>
          {#if blockedStore.has(artist.uri)}
            <button
              type="button"
              onclick={() => artist && void blockedStore.toggle({ uri: artist.uri, name: artist.name, imageUrl: artist.imageUrl })}
              class="inline-flex items-center gap-1.5 rounded-xl bg-red-500/15 px-3 py-2 text-xs font-medium text-red-300 transition-colors hover:bg-red-500/25"
              title={t("Listelerde ve radyolarda çalmaz. Engeli kaldırmak için tıkla.")}
            >
              <Icon name="block" size={13} />
              <span>{t("Engellendi")}</span>
            </button>
          {/if}
        </div>
      </div>
    </div>

    {#if artist.topTracks.length > 0}
      <div>
        <h2 class="mb-2.5 text-xs font-medium text-muted">{t("Popüler Parçalar")}</h2>
        <div class="flex flex-col" style="height: {Math.min(artist.topTracks.length * 52 + 44, 420)}px;">
          <TrackList tracks={artist.topTracks} contextUri={artist.uri} />
        </div>
      </div>
    {/if}

    {#if liked.length > 0}
      <div>
        <h2 class="mb-2.5 text-xs font-medium text-muted">{t("Beğendiğin Parçalar ({0})", liked.length)}</h2>
        <div class="flex flex-col" style="height: {Math.min(liked.length * 52 + 44, 420)}px;">
          <TrackList tracks={liked} playAsShown />
        </div>
      </div>
    {/if}

    {#if playlists.length > 0}
      <div>
        <h2 class="mb-3 text-[17px] font-bold tracking-tight text-ink">{t("Çalma Listeleri")}</h2>
        <div class="spox-grid grid grid-cols-[repeat(auto-fill,minmax(124px,1fr))] gap-x-5 gap-y-6">
          {#each playlists as playlist (playlist.id)}
            <button
              type="button"
              onclick={() => tabsStore.openPlaylistTab(playlist)}
              oncontextmenu={(e) => itemMenu.show(e, { ...playlist, kind: "playlist" })}
              class="spox-cover-card group flex min-w-0 flex-col gap-2.5 text-start"
            >
              <PlaylistCover imageUrl={playlist.imageUrl} alt={playlist.name} sizeClass="aspect-square w-full" />
              <div class="min-w-0">
                <div dir="auto" class="truncate text-xs font-medium text-ink">{playlist.name}</div>
                <div dir="auto" class="truncate text-[11px] text-muted">{playlist.ownerName}</div>
              </div>
            </button>
          {/each}
        </div>
      </div>
    {/if}

    {#if artist.albums.length > 0}
      <div>
        <h2 class="mb-3 text-[17px] font-bold tracking-tight text-ink">{t("Albümler")}</h2>
        <div class="spox-grid grid grid-cols-[repeat(auto-fill,minmax(124px,1fr))] gap-x-5 gap-y-6">
          {#each artist.albums as album (album.id)}
            <button
              type="button"
              onclick={() => tabsStore.openAlbumTab(album)}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "album", uri: album.uri, name: album.name })}
              class="spox-cover-card group flex min-w-0 flex-col gap-2.5 text-start"
            >
              <PlaylistCover imageUrl={album.imageUrl} alt={album.name} sizeClass="aspect-square w-full" />
              <div class="min-w-0">
                <div dir="auto" class="truncate text-xs font-medium text-ink">{album.name}</div>
                <div class="text-[11px] text-muted">{album.releaseDate.slice(0, 4) || t("Albüm")}</div>
              </div>
            </button>
          {/each}
        </div>
      </div>
    {/if}

    {#if artist.singles.length > 0}
      <div>
        <h2 class="mb-3 text-[17px] font-bold tracking-tight text-ink">{t("Tekliler & EP'ler")}</h2>
        <div class="spox-grid grid grid-cols-[repeat(auto-fill,minmax(124px,1fr))] gap-x-5 gap-y-6">
          {#each artist.singles as single (single.id)}
            <button
              type="button"
              onclick={() => tabsStore.openAlbumTab(single)}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "album", uri: single.uri, name: single.name })}
              class="spox-cover-card group flex min-w-0 flex-col gap-2.5 text-start"
            >
              <PlaylistCover imageUrl={single.imageUrl} alt={single.name} sizeClass="aspect-square w-full" />
              <div class="min-w-0">
                <div dir="auto" class="truncate text-xs font-medium text-ink">{single.name}</div>
                <div class="text-[11px] text-muted">{single.releaseDate.slice(0, 4) || t("Tekli")}</div>
              </div>
            </button>
          {/each}
        </div>
      </div>
    {/if}

    {#if artist.relatedArtists.length > 0}
      <div>
        <h2 class="mb-3 text-[17px] font-bold tracking-tight text-ink">{t("Benzer Sanatçılar")}</h2>
        <div class="-mx-2 grid gap-1 sm:grid-cols-3 lg:grid-cols-4">
          {#each artist.relatedArtists as rel (rel.id)}
            <button
              type="button"
              onclick={() => tabsStore.openArtistTab(rel)}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "artist", uri: rel.uri, name: rel.name })}
              class="flex items-center gap-2.5 rounded-xl p-2 text-start transition-colors hover:bg-white/[0.06]"
            >
              {#if rel.imageUrl}
                <img
                  src={cachedCoverUrl(rel.imageUrl, 36)}
                  alt={rel.name}
                  loading="lazy"
                  decoding="async"
                  class="h-9 w-9 shrink-0 rounded-full object-cover"
                />
              {:else}
                <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-white/[0.06] text-faint">
                  <Icon name="music" size={13} />
                </div>
              {/if}
              <span dir="auto" class="truncate text-xs font-medium text-ink">{rel.name}</span>
            </button>
          {/each}
        </div>
      </div>
    {/if}
  </div>
{/if}
