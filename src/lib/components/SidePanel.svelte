<script lang="ts">
  import { onward, t } from "../i18n";
  import { isOwnPlaylist } from "../playlistOwner";
  import { appState, type RightPaneMode } from "../stores/app.svelte";
  import { jamStore } from "../stores/jam.svelte";
  import { songRequestsStore } from "../stores/songRequests.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore, type SpoxTab } from "../stores/tabs.svelte";
  import FriendActivityPanel from "./FriendActivityPanel.svelte";
  import Icon from "./Icon.svelte";
  import JamPanel from "./JamPanel.svelte";
  import NowPlayingInfoPanel from "./NowPlayingInfoPanel.svelte";
  import QueuePanel from "./QueuePanel.svelte";
  import RecentPanel from "./RecentPanel.svelte";
  import Segmented from "./Segmented.svelte";
  import TrackList from "./TrackList.svelte";

  let { split }: { split: SpoxTab } = $props();

  /// The song itself is opened from the player bar, so its page needs no tab.
  const tabs = $derived([
    { id: "queue", label: t("Sıra"), title: t("Çalma Sırası") },
    ...(jamStore.current ? [{ id: "jam", label: "Jam", title: jamStore.title }] : []),
    { id: "friends", label: t("Arkadaşlar"), title: t("Arkadaş Etkinliği") },
  ]);
  const QUEUE_PAGES: { value: RightPaneMode; label: string }[] = [
    { value: "queue", label: t("Sıradaki") },
    { value: "recent", label: t("Geçmiş") },
  ];

  function startResize(e: MouseEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startW = appState.splitWidth;
    const onMove = (ev: MouseEvent) => appState.setSplitWidth(startW - (ev.clientX - startX) * onward);
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }
</script>

<button
  type="button"
  onmousedown={startResize}
  class="w-2 shrink-0 cursor-col-resize bg-transparent transition-colors hover:bg-white/[0.06]"
  title={t("Yan paneli boyutlandır")}
  aria-label={t("Yan paneli boyutlandır")}
></button>
<section
  style="width: {appState.splitWidth}px;"
  class="spox-page spox-panel-enter flex min-h-0 shrink-0 flex-col overflow-hidden rounded-2xl bg-panel p-5"
>
  <div class="mb-3.5 flex shrink-0 items-center justify-between gap-2 border-b border-white/[0.06] pb-2">
    {#if (split.kind === "now-playing" || split.kind === "lyrics") && appState.rightPaneMode === "info"}
      <h2 dir="auto" class="truncate text-[13px] font-semibold text-ink">{t("Çalan Parça")}</h2>
    {:else if split.kind === "now-playing" || split.kind === "lyrics"}
      <div class="flex min-w-0 items-center gap-4">
        {#each tabs as tab (tab.id)}
          {@const active =
            appState.rightPaneMode === tab.id || (tab.id === "queue" && appState.rightPaneMode === "recent")}
          <button
            type="button"
            onclick={() => (appState.rightPaneMode = tab.id as RightPaneMode)}
            title={tab.title}
            class="relative flex {tab.id === 'friends'
              ? 'min-w-0'
              : 'shrink-0'} pb-1 text-[13px] transition-colors {active
              ? 'font-semibold text-ink'
              : 'font-medium text-muted hover:text-dim'}"
          >
            <span dir="auto" class="truncate">{tab.label}</span>
            {#if tab.id === "jam"}
              <span class="ms-1.5 h-1.5 w-1.5 self-center rounded-full bg-accent"></span>
            {/if}
            {#if tab.id === "queue" && songRequestsStore.list.length > 0}
              <span
                class="ms-1 rounded-full bg-violet-500/25 px-1.5 text-[10px] leading-4 font-semibold text-violet-200"
                title={t("Şarkı istekleri")}
              >
                {songRequestsStore.list.length}
              </span>
            {/if}
            {#if active}
              <span class="absolute end-0 -bottom-[9px] start-0 h-[2px] rounded-full bg-accent"></span>
            {/if}
          </button>
        {/each}
      </div>
    {:else}
      <h2 dir="auto" class="truncate text-[13px] font-medium text-ink">{split.title}</h2>
    {/if}
    <button
      type="button"
      onclick={() => tabsStore.toggleSplit()}
      class="flex h-6 w-6 items-center justify-center rounded-lg text-muted hover:bg-white/[0.07] hover:text-white"
      aria-label={t("Bölünmüş paneli kapat")}
    >
      <Icon name="close" size={13} />
    </button>
  </div>

  {#if split.kind === "now-playing" || split.kind === "lyrics"}
    {#key appState.rightPaneMode}
      <div class="spox-view-enter flex min-h-0 flex-1 flex-col">
        {#if appState.rightPaneMode === "queue" || appState.rightPaneMode === "recent"}
          <div class="mb-3 self-start">
            <Segmented
              label={t("Çalma Sırası")}
              value={appState.rightPaneMode}
              options={QUEUE_PAGES}
              onSelect={(page) => (appState.rightPaneMode = page)}
            />
          </div>
        {/if}
        {#if appState.rightPaneMode === "queue"}
          <QueuePanel />
        {:else if appState.rightPaneMode === "jam"}
          <JamPanel />
        {:else if appState.rightPaneMode === "friends"}
          <FriendActivityPanel />
        {:else if appState.rightPaneMode === "recent"}
          <RecentPanel />
        {:else}
          <NowPlayingInfoPanel />
        {/if}
      </div>
    {/key}
  {:else if split.kind === "liked"}
    {#key "liked-split"}
      <TrackList
        tracks={spotifyStore.likedTracks}
        contextUri={spotifyStore.likedUri}
        compactMode={true}
        hasMore={spotifyStore.likedHasMore}
        loadingMore={spotifyStore.likedLoadingMore}
        onLoadMore={() => void spotifyStore.loadMoreLikedTracks()}
        emptyText={spotifyStore.likedLoadingMore || !spotifyStore.likedLoaded
          ? t("Beğenilen şarkılar yükleniyor...")
          : t("Beğenilen şarkı yok.")}
        errorText={spotifyStore.likedError}
        onRetry={() => void spotifyStore.loadLikedTracks(true)}
      />
    {/key}
  {:else if split.kind === "playlist" && split.playlistId}
    {@const spid = split.playlistId}
    {@const spMeta = spotifyStore.playlistMeta[spid]}
    {@const spSummary = spotifyStore.playlists.find((p) => p.id === spid)}
    {@const spLoaded = Boolean(spotifyStore.playlistTracks[spid])}
    {#key `split-${spid}`}
      <TrackList
        tracks={spotifyStore.playlistTracks[spid] ?? []}
        contextUri={split.playlistUri}
        playlistId={isOwnPlaylist(spSummary?.ownerName ?? split.subtitle) || spSummary?.collaborative
          ? spid
          : undefined}
        compactMode={true}
        hasMore={Boolean(spMeta?.hasMore)}
        loadingMore={Boolean(spMeta?.loadingMore)}
        onLoadMore={() => void spotifyStore.loadMorePlaylistTracks(spid)}
        emptyText={spMeta?.loadingMore || !spLoaded
          ? t("Parçalar yükleniyor...")
          : t("Bu çalma listesinde parça yok.")}
        errorText={spotifyStore.playlistErrors[spid]}
        onRetry={() => void spotifyStore.loadPlaylistTracks(spid, true)}
      />
    {/key}
  {:else}
    <NowPlayingInfoPanel />
  {/if}
</section>
