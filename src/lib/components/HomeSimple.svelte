<script lang="ts">
  import { t } from "../i18n";
  import { itemMenu } from "../itemMenu.svelte";
  import { mostPlayed } from "../mostPlayed";
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore, type TabKind } from "../stores/tabs.svelte";
  import Greeting from "./Greeting.svelte";
  import HomeLyrics from "./HomeLyrics.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import PlayingBars from "./PlayingBars.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";

  /** The quiet home page: the lyrics of the song, a few lists and the last songs. */
  let { onCreatePlaylist }: { onCreatePlaylist: () => void } = $props();

  const LISTS = 6;
  const SONGS = 5;

  const playback = $derived(spotifyStore.playback);
  const playing = $derived(Boolean(playback?.track && playback.isPlaying));
  const lists = $derived(mostPlayed(spotifyStore.playlists).slice(0, LISTS));
  const songs = $derived.by(() => {
    const seen = new Set([playback?.track?.uri]);
    return spotifyStore.recentTracks.filter(({ track }) => !seen.has(track.uri) && seen.add(track.uri)).slice(0, SONGS);
  });

  /// Zen hides the sidebar, so its pages are reached from here.
  const PAGES: { id: TabKind; title: string; icon: IconName }[] = [
    { id: "foryou", title: t("Sana Özel"), icon: "sparkles" },
    { id: "library", title: t("Kitaplığın"), icon: "disc" },
    { id: "liked", title: t("Beğenilenler"), icon: "heart" },
    { id: "downloads", title: t("İndirilenler"), icon: "download" },
    { id: "podcasts", title: t("Podcastler"), icon: "podcast" },
    { id: "activity", title: t("Etkinlik"), icon: "activity" },
  ];

  function open(id: TabKind, title: string) {
    tabsStore.openTab({ id, title, kind: id });
  }
</script>

{#snippet title(text: string, more?: { text: string; run: () => void })}
  <div class="mb-3 flex items-baseline justify-between gap-3">
    <h2 class="text-[15px] font-semibold tracking-tight text-ink">{text}</h2>
    {#if more}
      <button type="button" onclick={more.run} class="text-[12.5px] text-mid transition-colors hover:text-ink">
        {more.text}
      </button>
    {/if}
  </div>
{/snippet}

<div class="spox-page-scroll no-scrollbar @container min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <div class="mx-auto flex w-full max-w-[860px] flex-col pb-10 {look.pageIsLow ? 'gap-4' : 'gap-10 pt-6'}">
    <header class="flex flex-wrap items-center justify-between gap-4">
      <Greeting />
      {#if appState.layout === "zen"}
        <nav class="-mx-2 flex items-center gap-0.5" aria-label={t("Sayfalar")}>
          {#each PAGES as page (page.id)}
            <button
              type="button"
              onclick={() => open(page.id, page.title)}
              class="flex h-9 w-9 items-center justify-center rounded-xl text-mid transition-colors hover:bg-white/[0.07] hover:text-ink"
              title={page.title}
              aria-label={page.title}
            >
              <Icon name={page.icon} size={16} />
            </button>
          {/each}
          <button
            type="button"
            onclick={onCreatePlaylist}
            class="flex h-9 w-9 items-center justify-center rounded-xl text-mid transition-colors hover:bg-white/[0.07] hover:text-ink"
            title={t("Yeni Liste")}
            aria-label={t("Yeni Liste")}
          >
            <Icon name="plus" size={16} />
          </button>
          <button
            type="button"
            onclick={() => appState.setLayout("classic")}
            class="flex h-9 w-9 items-center justify-center rounded-xl text-mid transition-colors hover:bg-white/[0.07] hover:text-ink"
            title={t("Zen'den Çık")}
            aria-label={t("Zen'den Çık")}
          >
            <Icon name="arrange" size={16} />
          </button>
        </nav>
      {/if}
    </header>

    <HomeLyrics />

    {#if lists.length > 0}
      <section>
        {@render title(t("Listelerin"), { text: t("Tümü"), run: () => open("library", t("Kitaplığın")) })}
        <div class="grid grid-cols-1 gap-2 @md:grid-cols-2 @2xl:grid-cols-3">
          {#each lists as list (list.id)}
            {@const on = spotifyStore.isFrom(list.uri)}
            <div class="group relative flex items-center gap-3 rounded-2xl bg-white/[0.035] p-2 transition-colors hover:bg-white/[0.08]">
              <button
                type="button"
                onclick={() => tabsStore.openPlaylistTab(list)}
                oncontextmenu={(e) => itemMenu.show(e, { ...list, kind: "playlist" })}
                class="flex min-w-0 flex-1 items-center gap-3 text-start"
              >
                <PlaylistCover
                  playlistId={list.id}
                  imageUrl={list.imageUrl}
                  mosaicUrls={list.mosaicUrls}
                  alt=""
                  sizeClass="h-11 w-11"
                  roundedClass="rounded-xl"
                  iconSize={15}
                />
                <span dir="auto" class="truncate text-[13px] font-medium {on ? 'text-ok' : 'text-ink'}">{list.name}</span>
              </button>
              {#if on}<PlayingBars class="me-2 shrink-0 text-ok group-hover:hidden" />{/if}
              <button
                type="button"
                onclick={() => {
                  tabsStore.recordPlaylistVisit(list.id);
                  void spotifyStore.playOrPauseContext(list.uri);
                }}
                class="absolute end-2.5 flex h-8 w-8 items-center justify-center rounded-full bg-ink text-inverse opacity-0 transition-opacity group-hover:opacity-100 focus-visible:opacity-100"
                aria-label={t("{0} oynat", list.name)}
              >
                <Icon name={on && playing ? "pause" : "play"} size={12} />
              </button>
            </div>
          {/each}
        </div>
      </section>
    {/if}

    {#if songs.length > 0}
      <section>
        {@render title(t("Son Çalınanlar"), { text: t("Sana Özel"), run: () => open("foryou", t("Sana Özel")) })}
        <div class="-mx-2.5">
          {#each songs as { track, contextUri } (track.uri)}
            <button
              type="button"
              onclick={() => void spotifyStore.playTrack(track, contextUri ?? undefined)}
              oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track })}
              class="group flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-start transition-colors hover:bg-white/[0.05]"
            >
              <span dir="auto" class="min-w-0 flex-1 truncate text-[13.5px] text-ink">{track.name}</span>
              <span dir="auto" class="w-2/5 truncate text-[12.5px] text-mid">{track.artists.join(", ")}</span>
              <Icon name="play" size={12} class="shrink-0 text-mid opacity-0 transition-opacity group-hover:opacity-100" />
            </button>
          {/each}
        </div>
      </section>
    {/if}
  </div>
</div>
