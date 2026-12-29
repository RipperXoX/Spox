<script lang="ts">
  import { t } from "../i18n";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";
  import PlaylistBackdrop from "./PlaylistBackdrop.svelte";
  import TrackList from "./TrackList.svelte";
</script>

<div class="relative mb-5 flex min-h-24 shrink-0 items-end justify-between">
  <PlaylistBackdrop tracks={spotifyStore.likedTracks} />
  <div class="relative">
    <h1 class="text-2xl font-bold tracking-tight text-ink">{t("Beğenilen Şarkılar")}</h1>
    <p class="mt-0.5 text-xs text-muted">
      {spotifyStore.likedTotal > spotifyStore.likedTracks.length
        ? t("{0} / {1} parça", spotifyStore.likedTracks.length, spotifyStore.likedTotal)
        : t("{0} parça", spotifyStore.likedTracks.length)}
    </p>
  </div>
  <button
    type="button"
    onclick={() => spotifyStore.loadLikedTracks(true)}
    class="relative inline-flex items-center gap-1.5 rounded-xl bg-raised px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.09] hover:text-white"
  >
    <Icon name="refresh" size={13} />
    <span>{t("Yenile")}</span>
  </button>
</div>
<TrackList
  tracks={spotifyStore.likedTracks}
  contextUri={spotifyStore.likedUri}
  showFilter={true}
  hasMore={spotifyStore.likedHasMore}
  loadingMore={spotifyStore.likedLoadingMore}
  onLoadMore={() => void spotifyStore.loadMoreLikedTracks()}
  emptyText={spotifyStore.likedLoadingMore || !spotifyStore.likedLoaded
    ? t("Beğenilen şarkılar yükleniyor...")
    : t("Beğenilen şarkı bulunamadı.")}
  errorText={spotifyStore.likedError}
  onRetry={() => void spotifyStore.loadLikedTracks(true)}
/>
