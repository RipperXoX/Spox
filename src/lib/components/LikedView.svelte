<script lang="ts">
  import { tick } from "svelte";
  import { t } from "../i18n";
  import { likedFilter } from "../stores/likedFilter.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import ChipRow from "./ChipRow.svelte";
  import Icon from "./Icon.svelte";
  import PlaylistBackdrop from "./PlaylistBackdrop.svelte";
  import TrackList from "./TrackList.svelte";

  let scrolled = $state(false);

  const chosen = $derived(likedFilter.chosen);
  const tracks = $derived(likedFilter.songs(spotifyStore.likedTracks));
  const loading = $derived(spotifyStore.likedLoadingMore || !spotifyStore.likedLoaded);

  $effect(() => {
    if (spotifyStore.likedLoaded) void likedFilter.load();
  });

  // The filter is for all songs, not only for those that are loaded. Stops when a page brings
  // nothing new.
  let loadedForFilter = -1;
  $effect(() => {
    const { likedHasMore, likedLoadingMore, likedTracks } = spotifyStore;
    if (!chosen || !likedHasMore || likedLoadingMore || likedTracks.length === loadedForFilter) return;
    loadedForFilter = likedTracks.length;
    void spotifyStore.loadMoreLikedTracks();
  });

  const playing = $derived(spotifyStore.isFrom(spotifyStore.likedUri) && Boolean(spotifyStore.playback?.isPlaying));

  /// Plays what is on the page: all liked songs, or only those of the chosen filter.
  function play() {
    const uri = spotifyStore.likedUri;
    if (spotifyStore.isFrom(uri) || !chosen) void spotifyStore.playOrPauseContext(uri);
    else if (tracks.length > 0) void spotifyStore.playTrack(tracks[0], uri, 0, tracks);
  }

  function playShuffled() {
    const uri = spotifyStore.likedUri;
    if (spotifyStore.isFrom(uri)) void spotifyStore.toggleShuffle();
    else void spotifyStore.playContext(uri, true);
  }

  /// The cross makes the chosen button wider, and it may have been chosen on an earlier visit.
  function bringIntoView(button: HTMLElement) {
    const show = () =>
      button.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
    void tick().then(show);
  }
</script>

<div class="relative flex shrink-0 items-end justify-between transition-[min-height,margin] duration-200 {scrolled ? 'mb-3 min-h-0' : 'mb-5 min-h-24'}">
  <PlaylistBackdrop tracks={spotifyStore.likedTracks} />
  <div class="relative">
    <h1 class="text-2xl font-bold tracking-tight text-ink">{t("Beğenilen Şarkılar")}</h1>
    <p class="mt-0.5 text-xs text-muted {scrolled ? 'hidden' : ''}">
      {#if chosen}
        {t("{0} parça", tracks.length)}{spotifyStore.likedHasMore && loading ? ` · ${t("Yükleniyor...")}` : ""}
      {:else}
        {spotifyStore.likedTotal > spotifyStore.likedTracks.length
          ? t("{0} / {1} parça", spotifyStore.likedTracks.length, spotifyStore.likedTotal)
          : t("{0} parça", spotifyStore.likedTracks.length)}
      {/if}
    </p>
  </div>
  <div class="relative flex items-center gap-2">
    <button
      type="button"
      disabled={tracks.length === 0}
      onclick={play}
      class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-ink px-3.5 text-xs font-semibold text-inverse transition-colors hover:bg-white active:scale-95 disabled:opacity-40"
      title={playing ? t("Duraklat") : t("Oynat")}
      aria-label={playing ? t("Duraklat") : t("Listeyi oynat")}
    >
      <Icon name={playing ? "pause" : "play"} size={12} />
      <span>{playing ? t("Duraklat") : t("Oynat")}</span>
    </button>
    {#if !chosen}
      <button
        type="button"
        disabled={tracks.length === 0}
        onclick={playShuffled}
        class="relative flex h-9 w-9 items-center justify-center rounded-full transition-colors hover:bg-white/[0.06] active:scale-95 disabled:opacity-40 {spotifyStore.shuffle
          ? 'text-accent'
          : 'text-mid hover:text-white'}"
        title={spotifyStore.shuffle ? t("Karışık çalma açık") : t("Karıştırarak oynat")}
        aria-label={t("Karıştırarak oynat")}
      >
        <Icon name="shuffle" size={17} />
        {#if spotifyStore.shuffle}
          <span class="absolute bottom-1 h-1 w-1 rounded-full bg-accent"></span>
        {/if}
      </button>
    {/if}
    <button
      type="button"
      onclick={() => {
        void spotifyStore.loadLikedTracks(true);
        void likedFilter.load();
      }}
      class="relative inline-flex items-center gap-1.5 rounded-xl bg-raised px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.09] hover:text-white"
    >
      <Icon name="refresh" size={13} />
      <span>{t("Yenile")}</span>
    </button>
  </div>
</div>
{#if likedFilter.filters.length > 0}
  <div class="mb-4 shrink-0">
    <ChipRow label={t("Tür ve ruh hali")}>
      {#each likedFilter.filters as { title, tag } (tag)}
        {@const on = tag === chosen}
        <button
          type="button"
          aria-pressed={on}
          {@attach on && bringIntoView}
          onclick={() => likedFilter.toggle(tag)}
          class="flex h-8 shrink-0 scroll-mx-16 items-center gap-1.5 rounded-full px-3.5 text-xs font-medium whitespace-nowrap transition-colors {on
            ? 'bg-ink text-inverse'
            : 'bg-white/[0.07] text-soft hover:bg-white/[0.12] hover:text-white'}"
        >
          {title}
          {#if on}<Icon name="close" size={10} />{/if}
        </button>
      {/each}
    </ChipRow>
  </div>
{/if}
{#key chosen}
  <TrackList
    {tracks}
    bind:scrolled
    contextUri={spotifyStore.likedUri}
    playAsShown={chosen !== null}
    showFilter={true}
    hasMore={spotifyStore.likedHasMore}
    loadingMore={spotifyStore.likedLoadingMore}
    onLoadMore={() => void spotifyStore.loadMoreLikedTracks()}
    emptyText={loading ? t("Beğenilen şarkılar yükleniyor...") : t("Beğenilen şarkı bulunamadı.")}
    errorText={spotifyStore.likedError}
    onRetry={() => void spotifyStore.loadLikedTracks(true)}
  />
{/key}
