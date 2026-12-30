<script lang="ts">
  import { songTime } from "../format";
  import { t } from "../i18n";
  import { cachedCoverUrl } from "../ipc/commands";
  import { withKeys } from "../shortcuts";
  import { appState } from "../stores/app.svelte";
  import { sleepTimer } from "../stores/sleepTimer.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    /** The menu that is open above the bar. */
    menu: "song" | "sleep" | "devices" | null;
    /** The user holds the handle of the song position. */
    seeking: boolean;
    onFullscreen: () => void;
    onMini: () => void;
  }

  let { menu = $bindable(), seeking = $bindable(), onFullscreen, onMini }: Props = $props();

  let seekDraftMs = $state(0);
  let isDraggingVolume = $state(false);
  let volumeDraft = $state(70);

  const currentTrack = $derived(spotifyStore.playback?.track);
  const activeDevice = $derived(spotifyStore.playback?.device);
  const playing = $derived(
    spotifyStore.isAuthenticated ? Boolean(spotifyStore.playback?.isPlaying) : appState.isPlaying
  );
</script>

<footer data-tour="player" class="grid h-[82px] shrink-0 grid-cols-[minmax(140px,1fr)_minmax(220px,460px)_minmax(140px,1fr)] items-center gap-2 overflow-hidden border-t border-white/[0.045] bg-panel px-3.5 py-2 sm:gap-3 sm:px-4">
  <div class="flex min-w-0 items-center gap-3">
    {#if currentTrack?.albumImageUrl}
      <button
        type="button"
        onclick={() => {
          appState.rightPaneMode = "info";
          tabsStore.openNowPlayingSplit();
        }}
        class="shrink-0 overflow-hidden rounded-xl shadow-[0_6px_16px_rgba(0,0,0,0.4)] ring-1 ring-white/[0.08] transition-transform duration-150 hover:scale-[1.04]"
        title={t("Parça ve albüm bilgisini aç")}
      >
        <img
          src={cachedCoverUrl(currentTrack.albumImageUrl, 44)}
          alt={currentTrack.albumName}
          class="h-11 w-11 object-cover bg-white/[0.05]"
        />
      </button>
    {:else}
      <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-raised text-faint ring-1 ring-white/[0.05]">
        <Icon name="music" size={16} />
      </div>
    {/if}
    <div class="min-w-0">
      {#if currentTrack}
        <button
          type="button"
          onclick={() => (menu = menu === "song" ? null : "song")}
          oncontextmenu={(e) => {
            e.preventDefault();
            menu = "song";
          }}
          class="group flex max-w-full items-center gap-1 text-start text-[13px] font-medium text-ink transition-colors hover:text-accent-soft"
          title={t("Parça seçenekleri: İndir, Listeye Ekle, Kopyala...")}
        >
          <span dir="auto" class="truncate">{currentTrack.name}</span>
          <Icon name="more" size={12} class="shrink-0 text-faint opacity-60 transition-opacity group-hover:opacity-100" />
        </button>
      {:else}
        <div dir="auto" class="truncate text-[13px] font-medium text-ink">{t("Çalan parça yok")}</div>
      {/if}
      <div dir="auto" class="truncate text-[11.5px] text-muted">
        {#if currentTrack}
          {#if currentTrack.artistUris?.[0]}
            <button
              type="button"
              onclick={() => {
                const uri = currentTrack.artistUris?.[0];
                if (uri) tabsStore.openArtistTab({ uri, name: currentTrack.artists[0] ?? t("Sanatçı") });
              }}
              class="hover:text-ink hover:underline"
            >
              {currentTrack.artists.join(", ")}
            </button>
          {:else}
            {currentTrack.artists.join(", ")}
          {/if}
        {:else}
          {t("Dinlemek için bir parça seç")}
        {/if}
      </div>
    </div>

    {#if currentTrack && spotifyStore.isAuthenticated}
      {@const likedCurrent = spotifyStore.isTrackLiked(currentTrack.id)}
      <button
        type="button"
        onclick={() => spotifyStore.toggleLikeTrack(currentTrack)}
        class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-all duration-150 hover:bg-white/[0.06] active:scale-90 {likedCurrent
          ? 'text-ok'
          : 'text-muted hover:text-ink'}"
        title={likedCurrent ? t("Beğenilenlerden çıkar") : t("Beğen")}
        aria-label={t("Çalan parçayı beğen")}
      >
        <Icon name={likedCurrent ? "heart-filled" : "heart"} size={14} />
      </button>
    {/if}
  </div>

  <!-- Music runs from left to right in every language. -->
  <div dir="ltr" class="flex w-full flex-col items-center gap-1.5">
    <div class="flex items-center gap-2.5">
      <button
        type="button"
        disabled={!spotifyStore.isAuthenticated}
        onclick={() => spotifyStore.toggleShuffle()}
        class="relative flex h-8 w-8 items-center justify-center rounded-full transition-all duration-150 hover:bg-white/[0.07] active:scale-90 disabled:opacity-35 disabled:hover:bg-transparent {spotifyStore.shuffle
          ? 'text-accent'
          : 'text-mid hover:text-ink'}"
        title={withKeys(t("Karıştır"), "shuffle")}
        aria-label={t("Karıştır")}
      >
        <Icon name="shuffle" size={14} />
        {#if spotifyStore.shuffle}
          <span class="absolute bottom-0.5 h-1 w-1 rounded-full bg-accent"></span>
        {/if}
      </button>

      {#if currentTrack?.uri?.startsWith("spotify:episode:")}
        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() =>
            void spotifyStore.seekTo(Math.max(0, (spotifyStore.playback?.progressMs ?? 0) - 15000))}
          class="flex h-7 items-center justify-center rounded-lg px-1.5 text-[10.5px] font-medium text-mid transition-colors hover:bg-white/[0.07] hover:text-white"
          title={t("15 saniye geri sar")}
        >
          -15s
        </button>
      {/if}

      <button
        type="button"
        disabled={!spotifyStore.isAuthenticated}
        onclick={() => spotifyStore.previous()}
        class="flex h-8 w-8 items-center justify-center rounded-full text-dim transition-all duration-150 hover:bg-white/[0.08] hover:text-white active:scale-90 disabled:opacity-35 disabled:hover:bg-transparent"
        title={withKeys(t("Önceki parça"), "previous")}
        aria-label={t("Önceki parça")}
      >
        <Icon name="prev" size={15} />
      </button>

      <button
        type="button"
        disabled={!spotifyStore.isAuthenticated}
        onclick={() => spotifyStore.togglePlayPause()}
        class="flex h-9 w-9 items-center justify-center rounded-full bg-ink text-inverse shadow-[0_4px_16px_rgba(255,255,255,0.16)] transition-all duration-150 hover:scale-[1.07] hover:bg-white active:scale-95 disabled:opacity-40 disabled:shadow-none disabled:hover:scale-100"
        title={withKeys(t("Oynat / Duraklat"), "playPause")}
        aria-label={t("Oynat / Duraklat")}
      >
        <Icon name={playing ? "pause" : "play"} size={15} />
      </button>

      <button
        type="button"
        disabled={!spotifyStore.isAuthenticated}
        onclick={() => spotifyStore.next()}
        class="flex h-8 w-8 items-center justify-center rounded-full text-dim transition-all duration-150 hover:bg-white/[0.08] hover:text-white active:scale-90 disabled:opacity-35 disabled:hover:bg-transparent"
        title={withKeys(t("Sonraki parça"), "next")}
        aria-label={t("Sonraki parça")}
      >
        <Icon name="next" size={15} />
      </button>

      {#if currentTrack?.uri?.startsWith("spotify:episode:")}
        <button
          type="button"
          disabled={!spotifyStore.isAuthenticated}
          onclick={() =>
            void spotifyStore.seekTo(
              Math.min(
                currentTrack.durationMs || 0,
                (spotifyStore.playback?.progressMs ?? 0) + 15000
              )
            )}
          class="flex h-7 items-center justify-center rounded-lg px-1.5 text-[10.5px] font-medium text-mid transition-colors hover:bg-white/[0.07] hover:text-white"
          title={t("15 saniye ileri sar")}
        >
          +15s
        </button>
      {/if}

      <button
        type="button"
        disabled={!spotifyStore.isAuthenticated}
        onclick={() => spotifyStore.cycleRepeat()}
        class="relative flex h-8 w-8 items-center justify-center rounded-full transition-all duration-150 hover:bg-white/[0.07] active:scale-90 disabled:opacity-35 disabled:hover:bg-transparent {spotifyStore.repeatMode !==
        'off'
          ? 'text-accent'
          : 'text-mid hover:text-ink'}"
        title={spotifyStore.repeatMode === "track"
          ? t("Tek parça tekrarı")
          : spotifyStore.repeatMode === "context"
            ? t("Liste tekrarı")
            : withKeys(t("Tekrarla"), "repeat")}
        aria-label={t("Tekrarla")}
      >
        <Icon name={spotifyStore.repeatMode === "track" ? "repeat-one" : "repeat"} size={14} />
        {#if spotifyStore.repeatMode !== "off"}
          <span class="absolute bottom-0.5 h-1 w-1 rounded-full bg-accent"></span>
        {/if}
      </button>
    </div>

    {#if currentTrack}
      {@const displayedProgress = seeking ? seekDraftMs : (spotifyStore.playback?.progressMs ?? 0)}
      {@const seekPct = currentTrack.durationMs > 0
        ? Math.min(100, Math.max(0, (displayedProgress / currentTrack.durationMs) * 100))
        : 0}
      <div class="flex w-full items-center gap-2.5">
        <span class="w-9 shrink-0 text-end text-[10.5px] tabular-nums text-muted">
          {songTime(displayedProgress)}
        </span>
        <input
          type="range"
          min="0"
          max={currentTrack.durationMs}
          value={displayedProgress}
          style="--progress: {seekPct}%;"
          oninput={(e) => {
            seeking = true;
            seekDraftMs = Number((e.currentTarget as HTMLInputElement).value);
          }}
          onchange={(e) => {
            const targetMs = Number((e.currentTarget as HTMLInputElement).value);
            seekDraftMs = targetMs;
            void spotifyStore.seekTo(targetMs);
            seeking = false;
          }}
          onpointercancel={() => {
            seeking = false;
          }}
          class="spox-slider flex-1"
          aria-label={t("Parça konumu")}
        />
        <span class="w-9 shrink-0 text-[10.5px] tabular-nums text-muted">
          {songTime(currentTrack.durationMs)}
        </span>
      </div>
    {/if}
  </div>

  <div class="flex min-w-0 items-center justify-end gap-1.5">
    {#if spotifyStore.isAuthenticated}
      {@const lyricsOpen = tabsStore.activeTab?.kind === "lyrics"}
      {@const splitIsNowPlaying =
        tabsStore.splitTab?.kind === "now-playing" || tabsStore.splitTab?.kind === "lyrics"}
      {@const displayedVolume = isDraggingVolume
        ? volumeDraft
        : spotifyStore.muted
          ? 0
          : spotifyStore.lastVolume}

      <button
        type="button"
        onclick={() => (menu = menu === "sleep" ? null : "sleep")}
        class="hidden h-7 shrink-0 items-center gap-1 rounded-lg px-2 text-[11px] transition-colors lg:flex {sleepTimer.endsAt || sleepTimer.afterSong
          ? 'bg-white/[0.1] text-ink'
          : 'text-mid hover:bg-white/[0.05] hover:text-ink'}"
        title={t("Uyku Zamanlayıcısı")}
        aria-label={t("Uyku Zamanlayıcısı")}
      >
        <Icon name="activity" size={13} />
        {#if sleepTimer.endsAt}
          <span class="tabular-nums">{t("{0}dk", sleepTimer.minutesLeft)}</span>
        {:else if sleepTimer.afterSong}
          <span>{t("Şarkı sonu")}</span>
        {/if}
      </button>

      <button
        type="button"
        onclick={() => tabsStore.toggleLyricsMain()}
        class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-colors {lyricsOpen
          ? 'bg-white/[0.1] text-ink'
          : 'text-mid hover:bg-white/[0.05] hover:text-ink'}"
        title={t("Şarkı Sözleri (Büyük Ekran)")}
        aria-label={t("Şarkı Sözleri")}
      >
        <Icon name="lyrics" size={14} />
      </button>

      <button
        type="button"
        onclick={() => {
          if (splitIsNowPlaying && appState.rightPaneMode === "queue") {
            tabsStore.toggleSplit();
          } else {
            appState.rightPaneMode = "queue";
            tabsStore.openNowPlayingSplit();
          }
        }}
        class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-colors {splitIsNowPlaying && appState.rightPaneMode === 'queue'
          ? 'bg-white/[0.1] text-ink'
          : 'text-mid hover:bg-white/[0.05] hover:text-ink'}"
        title={t("Çalma Sırası")}
        aria-label={t("Çalma Sırası")}
      >
        <Icon name="queue" size={14} />
      </button>

      <button
        type="button"
        onclick={() => {
          if (splitIsNowPlaying && appState.rightPaneMode === "info") {
            tabsStore.toggleSplit();
          } else {
            appState.rightPaneMode = "info";
            tabsStore.openNowPlayingSplit();
          }
        }}
        class="hidden h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-colors lg:flex {splitIsNowPlaying && appState.rightPaneMode === 'info'
          ? 'bg-white/[0.1] text-ink'
          : 'text-mid hover:bg-white/[0.05] hover:text-ink'}"
        title={t("Parça ve Albüm Bilgisi")}
        aria-label={t("Parça ve Albüm Bilgisi")}
      >
        <Icon name="info" size={14} />
      </button>
      <button
        type="button"
        onclick={() => {
          menu = menu === "devices" ? null : "devices";
          if (menu === "devices") void spotifyStore.refreshDevices();
        }}
        class="flex h-8 items-center gap-1.5 rounded-xl px-2.5 text-[12px] transition-colors {menu === "devices"
          ? 'bg-white/[0.09] text-ink'
          : 'text-mid hover:bg-white/[0.05] hover:text-soft'}"
        title={t("Çalma Cihazı")}
      >
        <Icon name="device" size={14} />
        <span dir="auto" class="hidden max-w-24 truncate xl:inline">
          {activeDevice?.name ?? (spotifyStore.localEngine?.running ? "Spox" : t("Cihazlar"))}
        </span>
      </button>

      <div
        class="hidden items-center gap-1.5 md:flex"
        onwheel={(e) => {
          e.preventDefault();
          void spotifyStore.nudgeVolume(e.deltaY < 0 ? 5 : -5);
        }}
      >
        <button
          type="button"
          onclick={() => spotifyStore.toggleMute()}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-muted hover:bg-white/[0.05] hover:text-ink"
          title={spotifyStore.muted ? t("Sesi aç") : t("Sessize al")}
          aria-label={t("Sessize al")}
        >
          <Icon name={spotifyStore.muted ? "volume-mute" : "volume"} size={14} />
        </button>
        <input
          type="range"
          min="0"
          max="100"
          value={displayedVolume}
          style="--progress: {displayedVolume}%;"
          oninput={(e) => {
            const nextVol = Number((e.currentTarget as HTMLInputElement).value);
            isDraggingVolume = true;
            volumeDraft = nextVol;
            void spotifyStore.changeVolume(nextVol);
          }}
          onchange={(e) => {
            const nextVol = Number((e.currentTarget as HTMLInputElement).value);
            volumeDraft = nextVol;
            isDraggingVolume = false;
            void spotifyStore.changeVolume(nextVol);
          }}
          onpointerup={() => {
            isDraggingVolume = false;
          }}
          onpointercancel={() => {
            isDraggingVolume = false;
          }}
          class="spox-slider w-12 lg:w-16 xl:w-24"
          aria-label={t("Ses seviyesi")}
        />
      </div>
    {/if}

    <button
      type="button"
      onclick={onFullscreen}
      class="flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-white/[0.05] hover:text-soft"
      title={withKeys(t("Tam Ekran Oynatıcı"), "fullscreen")}
      aria-label={t("Tam Ekran Oynatıcı")}
    >
      <Icon name="maximize" size={14} />
    </button>

    <button
      type="button"
      onclick={onMini}
      class="flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-white/[0.05] hover:text-soft"
      title={withKeys(t("Mini Oynatıcı, her zaman üstte"), "mini")}
      aria-label={t("Mini Oynatıcı")}
    >
      <Icon name="mini" size={14} />
    </button>

    <button
      type="button"
      onclick={() => appState.togglePlayerPosition()}
      class="flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-white/[0.05] hover:text-soft"
      title={t("Oynatıcı çubuğunu üste/alta taşı")}
      aria-label={t("Oynatıcı çubuğu konumu")}
    >
      <Icon name="swap" size={14} />
    </button>
  </div>
</footer>
