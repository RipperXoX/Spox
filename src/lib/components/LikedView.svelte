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
