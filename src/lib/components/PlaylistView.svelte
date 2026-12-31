<script lang="ts">
  import { toCoverImage } from "../coverImage";
  import { errorMessage } from "../errorMessage";
  import { totalTime } from "../format";
  import { t } from "../i18n";
  import { setPlaylistFollowed } from "../ipc/commands";
  import { isOwnPlaylist, ownerLabel } from "../playlistOwner";
  import { appState } from "../stores/app.svelte";
  import { blends } from "../stores/blends.svelte";
  import { downloadsStore } from "../stores/downloads.svelte";
  import { playlistEdits } from "../stores/playlistEdits.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore, type SpoxTab } from "../stores/tabs.svelte";
  import BlendBar from "./BlendBar.svelte";
  import Icon from "./Icon.svelte";
  import PlaylistBackdrop from "./PlaylistBackdrop.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import PlaylistPeople from "./PlaylistPeople.svelte";
  import TrackList from "./TrackList.svelte";

  interface Props {
    tab: SpoxTab;
    /** The id of the playlist in `tab`. */
    pid: string;
    onEdit: (playlist: { id: string; name: string; description: string; coverUrl: string | null }) => void;
  }

  let { tab, pid, onEdit }: Props = $props();

  /** Kept in Spox itself, so it is not larger than it has to be. */
  const BLEND_COVER_PX = 360;
  const CARE_PAGES = ["copies", "clean"] as const;

  let menuOpen = $state(false);
  let scrolled = $state(false);
  let askedToRemove = $state(false);
  let coverInput = $state<HTMLInputElement | null>(null);
  let coverBusy = $state(false);
  let scroller = $state<HTMLElement | null>(null);
  const whole = $derived(blends.of(pid) !== null);

  $effect.pre(() => {
    void pid;
    scrolled = false;
  });

  const summary = $derived(spotifyStore.playlists.find((p) => p.id === pid));
  const tracks = $derived(spotifyStore.playlistTracks[pid] ?? []);
  const meta = $derived(spotifyStore.playlistMeta[pid]);
  const loaded = $derived(Boolean(spotifyStore.playlistTracks[pid]));
  const canEdit = $derived(isOwnPlaylist(summary?.ownerName ?? tab.subtitle));
  const duration = $derived(totalTime(tracks));
  const downloadedCount = $derived(downloadsStore.getPlaylistDownloadedCount(pid));
  const allDownloaded = $derived(downloadsStore.isPlaylistFullyDownloaded(pid));
  const downloading = $derived(Boolean(downloadsStore.downloadingLists[pid]));
  const coverUrl = $derived(blends.coverOf(pid) ?? summary?.imageUrl ?? tab.imageUrl ?? null);
  const mosaicUrls = $derived.by(() => {
    if (summary?.mosaicUrls?.length) return summary.mosaicUrls;
    if (tab.mosaicUrls?.length) return tab.mosaicUrls;
    if (coverUrl) return [];
    const covers = tracks.map((track) => track.albumImageUrl).filter((url): url is string => Boolean(url));
    return [...new Set(covers)].slice(0, 4);
  });
  const playing = $derived(spotifyStore.isFrom(tab.playlistUri) && Boolean(spotifyStore.playback?.isPlaying));

  async function toggleInLibrary(inLibrary: boolean) {
    const id = pid;
    if (inLibrary && !askedToRemove) {
      askedToRemove = true;
      spotifyStore.showToast(t("Onaylamak için tekrar tıklayın"));
      setTimeout(() => (askedToRemove = false), 4000);
      return;
    }
    askedToRemove = false;
    try {
      await setPlaylistFollowed(id, !inLibrary);
      if (inLibrary) {
        spotifyStore.playlists = spotifyStore.playlists.filter((p) => p.id !== id);
        spotifyStore.showToast(t("Liste kitaplıktan kaldırıldı"));
        tabsStore.closeTab(`playlist:${id}`);
      } else {
        spotifyStore.showToast(t("Liste kitaplığa eklendi"));
        void spotifyStore.loadAuthenticatedData(true);
      }
    } catch (e) {
      spotifyStore.showToast(t("Liste güncellenemedi: {0}", errorMessage(e)));
    }
  }

  async function setCover(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    // Picking the same file again must fire the event again.
    input.value = "";
    if (!file || coverBusy) return;
    coverBusy = true;
    try {
      if (blends.of(pid)) blends.setCover(pid, await toCoverImage(file, BLEND_COVER_PX));
      else await playlistEdits.setCover(pid, await toCoverImage(file));
    } catch (err) {
      spotifyStore.showToast(t("Kapak değişmedi: {0}", errorMessage(err)));
    } finally {
      coverBusy = false;
    }
  }
</script>

<!-- With its card above the songs a Blend scrolls as a whole, or little of the list would be seen. -->
<div
  bind:this={scroller}
  class={whole ? "spox-page-scroll no-scrollbar flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto" : "contents"}
>
<div class="spox-head {scrolled ? 'small' : ''} relative mb-5 flex shrink-0 flex-wrap items-end gap-5">
  <PlaylistBackdrop coverUrl={coverUrl ?? mosaicUrls[0]} {tracks} />
  <div class="spox-head-cover group relative h-32 w-32 shrink-0 max-lg:h-20 max-lg:w-20">
    <PlaylistCover
      imageUrl={coverUrl}
      {mosaicUrls}
      alt={tab.title}
      sizeClass="h-full w-full shadow-xl"
      roundedClass="rounded-2xl"
      iconSize={30}
    />
    {#if canEdit || blends.of(pid)}
      <button
        type="button"
        disabled={coverBusy}
        onclick={() => coverInput?.click()}
        class="spox-cover-edit absolute inset-0 flex items-center justify-center rounded-2xl text-xs font-medium transition-opacity focus-visible:opacity-100 group-hover:opacity-100 {coverBusy
          ? 'opacity-100'
          : 'opacity-0'}"
        aria-label={t("Kapak fotoğrafını değiştir")}
      >
        {coverBusy ? t("Yükleniyor...") : t("Fotoğraf Seç")}
      </button>
    {/if}
  </div>

  <div class="spox-head-text relative min-w-0 flex-1">
    <div class="flex items-center gap-2 text-[11px] font-medium uppercase tracking-wider text-dim">
      <span>{blends.of(pid) ? "Blend" : t("Çalma Listesi")}</span>
      {#if summary?.collaborative}
        <span class="text-accent-soft">{t("• Ortak")}</span>
      {/if}
      {#if allDownloaded}
        <span class="text-accent-soft">{t("• İndirildi")}</span>
      {/if}
    </div>
    <h1 dir="auto" class="mt-0.5 truncate text-3xl font-bold tracking-tight text-ink">
      {tab.title}
    </h1>
    {#if summary?.description && !blends.of(pid)}
      <p dir="auto" class="mt-1 line-clamp-1 text-xs text-mid">{summary.description}</p>
    {/if}
    <PlaylistPeople
      playlistId={pid}
      ownerText={ownerLabel(tab.subtitle)}
      details={[
        meta?.total || tracks.length ? t("{0} parça", meta?.total || tracks.length) : "",
        duration,
      ]
        .filter(Boolean)
        .join(" • ")}
      members={blends.of(pid)?.members.map((p) => ({ ...p, isArtist: false }))}
      version={tracks}
    />

    <div class="mt-3 flex flex-wrap items-center gap-2">
      <button
        type="button"
        onclick={() => void spotifyStore.playOrPauseContext(tab.playlistUri)}
        class="inline-flex h-8 items-center gap-1.5 rounded-xl bg-ink px-3.5 text-xs font-semibold text-inverse transition-colors hover:bg-white active:scale-95"
        title={playing ? t("Duraklat") : t("Oynat")}
        aria-label={playing ? t("Duraklat") : t("Listeyi oynat")}
      >
        <Icon name={playing ? "pause" : "play"} size={12} />
        <span>{playing ? t("Duraklat") : t("Oynat")}</span>
      </button>

      <button
        type="button"
        onclick={() => {
          const plUri = tab.playlistUri;
          if (plUri && spotifyStore.lastContextUri === plUri && spotifyStore.playback?.track) {
            void spotifyStore.toggleShuffle();
          } else {
            void spotifyStore.playContext(plUri, true);
          }
        }}
        class="relative flex h-9 w-9 items-center justify-center rounded-full transition-colors hover:bg-white/[0.06] active:scale-95 {spotifyStore.shuffle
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

      <button
        type="button"
        onclick={() => {
          if (downloading) {
            downloadsStore.stopDownloads();
            return;
          }
          void downloadsStore.downloadTrackList(spotifyStore.playlistTracks[pid] ?? [], {
            id: pid,
            uri: tab.playlistUri ?? `spotify:playlist:${pid}`,
            name: summary?.name || tab.title || t("Çalma Listesi"),
            ownerName: summary?.ownerName ?? tab.subtitle ?? "",
            imageUrl: coverUrl,
            mosaicUrls,
          });
        }}
        class="flex h-9 w-9 items-center justify-center rounded-full transition-colors hover:bg-white/[0.06] active:scale-95 {allDownloaded || downloading
          ? 'text-accent-soft'
          : 'text-mid hover:text-white'}"
        title={downloading
          ? t("İndirmeyi durdur")
          : allDownloaded
            ? t("İndirildi ({0} parça)", downloadedCount)
            : downloadedCount > 0
              ? t("Eksikleri indir ({0}/{1} indirildi)", downloadedCount, meta?.total ?? tracks.length)
              : t("Tümünü çevrimdışı önbelleğe indir")}
        aria-label={downloading ? t("İndirmeyi durdur") : t("Listeyi indir")}
      >
        {#if downloading}
          <span class="flex h-[20px] w-[20px] items-center justify-center rounded-full border-[1.75px] border-accent-soft">
            <span class="h-[7px] w-[7px] rounded-[1.5px] bg-accent-soft"></span>
          </span>
        {:else if allDownloaded}
          <span class="flex h-[20px] w-[20px] items-center justify-center rounded-full border-[1.75px] border-accent-soft">
            <Icon name="check" size={11} />
          </span>
        {:else}
          <Icon name="download" size={17} />
        {/if}
      </button>

      {#if !canEdit}
        {@const inLib = spotifyStore.playlists.some((p) => p.id === pid)}
        <button
          type="button"
          onclick={() => void toggleInLibrary(inLib)}
          class="flex h-9 w-9 items-center justify-center rounded-full transition-colors hover:bg-white/[0.06] active:scale-95 {inLib
            ? 'text-accent-soft hover:text-red-300'
            : 'text-mid hover:text-white'}"
          title={inLib ? t("Kitaplıktan kaldır") : t("Kitaplığa ekle")}
          aria-label={inLib ? t("Kitaplıktan kaldır") : t("Kitaplığa ekle")}
        >
          <Icon name={inLib ? "check" : "plus"} size={17} />
        </button>
      {/if}

      <div class="relative">
        <button
          type="button"
          onclick={() => (menuOpen = !menuOpen)}
          class="flex h-9 w-9 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.06] hover:text-white active:scale-95"
          title={t("Diğer seçenekler")}
          aria-label={t("Diğer seçenekler")}
        >
          <Icon name="more" size={17} />
        </button>

        {#if menuOpen}
          <div
            class="fixed inset-0 z-40"
            role="presentation"
            onclick={() => (menuOpen = false)}
          ></div>
          <div
            class="absolute top-10 {scrolled ? 'end-0' : 'start-0'} z-50 w-52 rounded-2xl bg-raised p-1.5 text-[12.5px] shadow-[0_18px_48px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
            role="menu"
          >
            {#if canEdit}
              <button
                type="button"
                onclick={() => {
                  menuOpen = false;
                  onEdit({
                    id: pid,
                    name: summary?.name || tab.title || "",
                    description: summary?.description ?? "",
                    coverUrl: summary?.imageUrl ?? null,
                  });
                }}
                class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft hover:bg-white/[0.07] hover:text-white"
              >
                <Icon name="settings" size={13} />
                <span>{t("Düzenle / Gizlilik")}</span>
              </button>

              <button
                type="button"
                onclick={() => {
                  menuOpen = false;
                  coverInput?.click();
                }}
                class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft hover:bg-white/[0.07] hover:text-white"
              >
                <Icon name="image" size={13} />
                <span>{t("Kapak Fotoğrafı Seç")}</span>
              </button>

              <button
                type="button"
                onclick={async () => {
                  menuOpen = false;
                  if (!summary?.collaborative) {
                    await playlistEdits.setCollaborative(pid, true);
                  }
                  await spotifyStore.copyShareLink(
                    `https://open.spotify.com/playlist/${pid}`,
                    t("Katkı davet")
                  );
                }}
                class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft hover:bg-white/[0.07] hover:text-white"
              >
                <Icon name="users" size={13} />
                <span>{t("Katkıya Davet Et")}</span>
              </button>

              {#if summary?.collaborative}
                <button
                  type="button"
                  onclick={() => {
                    menuOpen = false;
                    void playlistEdits.setCollaborative(pid, false);
                  }}
                  class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-amber-300 hover:bg-white/[0.07]"
                >
                  <Icon name="close" size={13} />
                  <span>{t("Ortak Listeyi Kapat")}</span>
                </button>
              {/if}
            {/if}

            <button
              type="button"
              onclick={() => {
                menuOpen = false;
                void spotifyStore.enqueuePlaylist(pid, `spotify:playlist:${pid}`);
              }}
              class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft hover:bg-white/[0.07] hover:text-white"
            >
              <Icon name="queue" size={13} />
              <span>{t("Sıraya Ekle")}</span>
            </button>

            <button
              type="button"
              onclick={() => {
                menuOpen = false;
                const pinnedNow = appState.togglePinPlaylist(pid);
                spotifyStore.showToast(
                  pinnedNow ? t("Liste üstte sabitlendi") : t("Sabitleme kaldırıldı")
                );
              }}
              class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft hover:bg-white/[0.07] hover:text-white"
            >
              <Icon name="pin" size={13} class={appState.isPlaylistPinned(pid) ? "text-accent-soft" : ""} />
              <span>{appState.isPlaylistPinned(pid) ? t("Sabitlemeyi Kaldır") : t("Listeyi Sabitle")}</span>
            </button>

            <button
              type="button"
              onclick={() => {
                menuOpen = false;
                void spotifyStore.copyShareLink(
                  `https://open.spotify.com/playlist/${pid}`,
                  t("Çalma listesi")
                );
              }}
              class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft hover:bg-white/[0.07] hover:text-white"
            >
              <Icon name="link" size={13} />
              <span>{t("Bağlantıyı Paylaş")}</span>
            </button>

            <button
              type="button"
              onclick={() => {
                menuOpen = false;
                void spotifyStore.loadPlaylistTracks(pid, true);
              }}
              class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft hover:bg-white/[0.07] hover:text-white"
            >
              <Icon name="refresh" size={13} />
              <span>{t("Listeyi Yenile")}</span>
            </button>

            {#each CARE_PAGES.slice(0, canEdit ? 2 : 1) as page (page)}
              <button
                type="button"
                onclick={() => {
                  menuOpen = false;
                  appState.playlistCare = {
                    id: pid,
                    name: summary?.name || tab.title || "",
                    canEdit: canEdit,
                    page,
                  };
                }}
                class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft hover:bg-white/[0.07] hover:text-white"
              >
                <Icon name={page === "copies" ? "copy" : "leaf"} size={13} />
                <span>{page === "copies" ? t("Yedekle ve Dışa Aktar") : t("Listeyi Temizle")}</span>
              </button>
            {/each}

            <div class="my-1 h-px bg-white/[0.06]"></div>

            <button
              type="button"
              onclick={() => {
                const inLib = Boolean(spotifyStore.playlists.some((p) => p.id === pid));
                void toggleInLibrary(inLib);
                if (!inLib || !askedToRemove) {
                  menuOpen = false;
                }
              }}
              class="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start transition-colors {askedToRemove
                ? 'bg-red-500/20 text-red-200'
                : 'text-red-300 hover:bg-red-500/12'}"
            >
              <Icon name="close" size={13} />
              <span>
                {spotifyStore.playlists.some((p) => p.id === pid)
                  ? askedToRemove
                    ? t("Silmeyi Onayla")
                    : isOwnPlaylist(summary?.ownerName)
                      ? t("Listeyi Sil")
                      : t("Kitaplıktan Kaldır")
                  : t("Kitaplığa Ekle")}
              </span>
            </button>
          </div>
        {/if}
      </div>
    </div>
  </div>
</div>
{#key pid}
  <BlendBar
    playlistId={pid}
    name={tab.title}
    ownerName={summary?.ownerName ?? tab.subtitle}
    {tracks}
    {coverUrl}
    onPickCover={() => coverInput?.click()}
  />
  <TrackList
    {tracks}
    page={whole ? scroller : null}
    bind:scrolled
    contextUri={tab.playlistUri}
    playlistId={canEdit || summary?.collaborative ? pid : undefined}
    showFilter={true}
    hasMore={Boolean(meta?.hasMore)}
    loadingMore={Boolean(meta?.loadingMore)}
    onLoadMore={() => void spotifyStore.loadMorePlaylistTracks(pid)}
    emptyText={meta?.loadingMore || !loaded
      ? t("Parçalar yükleniyor...")
      : t("Bu çalma listesinde henüz parça yok.")}
    errorText={spotifyStore.playlistErrors[pid]}
    onRetry={() => void spotifyStore.loadPlaylistTracks(pid, true)}
  />
{/key}
</div>
<input
  bind:this={coverInput}
  type="file"
  accept="image/*"
  onchange={(e) => void setCover(e)}
  class="hidden"
/>
