<script lang="ts">
  import { onMount } from "svelte";
  import TabBar from "./lib/components/TabBar.svelte";
  import CommandPalette from "./lib/components/CommandPalette.svelte";
  import LoginView from "./lib/components/LoginView.svelte";
  import TrackList from "./lib/components/TrackList.svelte";
  import { appState, type LayoutProfile } from "./lib/stores/app.svelte";
  import { tabsStore } from "./lib/stores/tabs.svelte";
  import { spotifyStore } from "./lib/stores/spotify.svelte";
  import { getSystemHealth, type SystemHealth } from "./lib/ipc/commands";

  let health = $state<SystemHealth | null>(null);
  let searchQuery = $state("");
  let devicesMenuOpen = $state(false);

  const layouts: { id: LayoutProfile; label: string }[] = [
    { id: "classic", label: "Klasik" },
    { id: "compact", label: "Kompakt" },
    { id: "zen", label: "Odak / Zen" },
  ];

  $effect(() => {
    const active = tabsStore.activeTab;
    if (active?.kind === "playlist" && active.playlistId && spotifyStore.isAuthenticated) {
      void spotifyStore.loadPlaylistTracks(active.playlistId);
    }
  });

  // Eco-aware playback polling: slower in Eco Mode and paused when hidden.
  $effect(() => {
    if (!spotifyStore.isAuthenticated) return;
    const intervalMs = appState.ecoMode ? 15000 : 5000;
    const id = setInterval(() => {
      if (!document.hidden) {
        void spotifyStore.refreshPlayback();
      }
    }, intervalMs);
    return () => clearInterval(id);
  });

  onMount(() => {
    void getSystemHealth().then((res) => {
      health = res;
      if (res.onBattery) {
        appState.ecoMode = true;
      }
    });
    void spotifyStore.bootstrap();

    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        appState.toggleCommandPalette();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  async function handleSearchSubmit(e: SubmitEvent) {
    e.preventDefault();
    await spotifyStore.search(searchQuery);
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }
</script>

<div
  class="flex h-screen w-screen flex-col overflow-hidden bg-[#0b0c10] text-zinc-100 {appState.ecoMode
    ? 'eco-mode'
    : ''}"
  style="background-image: radial-gradient(circle at 15% 0%, var(--spox-ambient-1), transparent 45%), radial-gradient(circle at 85% 100%, var(--spox-ambient-2), transparent 40%);"
>
  <TabBar />

  {#if appState.playerPosition === "top"}
    {@render playerBar()}
  {/if}

  <div class="flex flex-1 overflow-hidden">
    {#if appState.layout !== "zen"}
      <aside
        class="flex flex-col border-r border-white/8 bg-[#0f1117]/70 p-2.5 transition-all {appState.layout ===
        'compact'
          ? 'w-16 items-center'
          : 'w-60'}"
      >
        <div class="mb-2 text-[11px] font-medium uppercase tracking-wider text-zinc-500">
          {appState.layout === "compact" ? "Nav" : "Gezinme"}
        </div>

        <nav class="flex flex-col gap-1">
          {#each tabsStore.tabs.filter((t) => t.kind !== "playlist") as tab (tab.id)}
            <button
              type="button"
              onclick={() => (tabsStore.activeTabId = tab.id)}
              class="flex items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs transition-colors {tabsStore.activeTabId ===
              tab.id
                ? 'bg-white/10 text-white'
                : 'text-zinc-400 hover:bg-white/5 hover:text-zinc-200'}"
              title={tab.title}
            >
              <span class="h-2 w-2 shrink-0 rounded-full bg-emerald-400/75"></span>
              {#if appState.layout !== "compact"}
                <span class="truncate">{tab.title}</span>
              {/if}
            </button>
          {/each}
        </nav>

        {#if spotifyStore.isAuthenticated && appState.layout !== "compact"}
          <div class="mt-4 mb-1.5 flex items-center justify-between px-1 text-[11px] font-medium uppercase tracking-wider text-zinc-500">
            <span>Çalma Listelerin</span>
            <span class="text-[10px] text-zinc-600">{spotifyStore.playlists.length}</span>
          </div>

          <div class="flex-1 space-y-0.5 overflow-y-auto pr-1">
            {#each spotifyStore.playlists as pl (pl.id)}
              <button
                type="button"
                onclick={() => tabsStore.openPlaylistTab(pl)}
                class="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-xs text-zinc-400 transition-colors hover:bg-white/6 hover:text-zinc-100 {tabsStore.activeTabId ===
                `playlist:${pl.id}`
                  ? 'bg-white/10 text-white'
                  : ''}"
                title={`${pl.name} (${pl.trackCount} parça)`}
              >
                {#if pl.imageUrl}
                  <img
                    src={pl.imageUrl}
                    alt={pl.name}
                    loading="lazy"
                    decoding="async"
                    class="h-6 w-6 shrink-0 rounded object-cover"
                  />
                {:else}
                  <div class="h-6 w-6 shrink-0 rounded bg-white/10"></div>
                {/if}
                <span class="truncate">{pl.name}</span>
              </button>
            {/each}
          </div>
        {/if}

        {#if appState.layout !== "compact"}
          <div class="mt-3 rounded-lg border border-white/8 bg-white/[0.03] p-2.5 text-[11px] text-zinc-400">
            <div class="mb-1.5 font-medium text-zinc-200">Yerleşim Profili</div>
            <div class="flex gap-1">
              {#each layouts as item (item.id)}
                <button
                  type="button"
                  onclick={() => appState.setLayout(item.id)}
                  class="flex-1 rounded px-1.5 py-1 text-[10px] {appState.layout === item.id
                    ? 'bg-emerald-500/20 text-emerald-300'
                    : 'bg-white/5 text-zinc-400 hover:text-zinc-200'}"
                >
                  {item.label}
                </button>
              {/each}
            </div>
          </div>
        {/if}
      </aside>
    {/if}

    <main class="flex flex-1 gap-3 overflow-hidden p-4">
      <section class="flex flex-1 flex-col overflow-y-auto rounded-xl border border-white/8 bg-[#12141b]/75 p-6">
        {#if spotifyStore.bootstrapping}
          <div class="flex flex-1 items-center justify-center text-xs text-zinc-400">
            Spox başlatılıyor...
          </div>
        {:else if !spotifyStore.isAuthenticated && tabsStore.activeTab?.kind !== "settings"}
          <LoginView />
        {:else if tabsStore.activeTab?.kind === "liked"}
          <div class="mb-4 flex items-center justify-between">
            <div>
              <p class="text-xs uppercase tracking-widest text-emerald-400">Sabitlenmiş Sekme</p>
              <h1 class="mt-1 text-2xl font-semibold text-white">Beğenilen Şarkılar</h1>
            </div>
            <button
              type="button"
              onclick={() => spotifyStore.loadAuthenticatedData(true)}
              class="rounded-md border border-white/10 px-3 py-1.5 text-xs text-zinc-300 hover:bg-white/8"
            >
              Yenile
            </button>
          </div>
          <TrackList tracks={spotifyStore.likedTracks} emptyText="Beğenilen şarkı bulunamadı." />
        {:else if tabsStore.activeTab?.kind === "playlist" && tabsStore.activeTab.playlistId}
          {@const pid = tabsStore.activeTab.playlistId}
          <div class="mb-4 flex items-center justify-between">
            <div>
              <p class="text-xs uppercase tracking-widest text-emerald-400">Çalma Listesi</p>
              <h1 class="mt-1 text-2xl font-semibold text-white">{tabsStore.activeTab.title}</h1>
            </div>
            <button
              type="button"
              onclick={() => spotifyStore.loadPlaylistTracks(pid, true)}
              class="rounded-md border border-white/10 px-3 py-1.5 text-xs text-zinc-300 hover:bg-white/8"
            >
              Yenile
            </button>
          </div>
          <TrackList
            tracks={spotifyStore.playlistTracks[pid] ?? []}
            contextUri={tabsStore.activeTab.playlistUri}
            emptyText="Parçalar yükleniyor..."
          />
        {:else if tabsStore.activeTab?.kind === "search"}
          <div class="mb-4">
            <h1 class="text-2xl font-semibold text-white">Keşfet &amp; Ara</h1>
            <form onsubmit={handleSearchSubmit} class="mt-3 flex gap-2">
              <input
                type="text"
                bind:value={searchQuery}
                placeholder="Şarkı, sanatçı veya çalma listesi ara..."
                class="flex-1 rounded-lg border border-white/12 bg-[#0b0c10] px-3.5 py-2 text-sm text-white placeholder-zinc-500 outline-none focus:border-emerald-400/70"
              />
              <button
                type="submit"
                disabled={spotifyStore.searching}
                class="rounded-lg bg-emerald-400 px-4 py-2 text-xs font-semibold text-black hover:bg-emerald-300 disabled:opacity-50"
              >
                {spotifyStore.searching ? "Aranıyor..." : "Ara"}
              </button>
            </form>
          </div>

          {#if spotifyStore.searchResults.playlists.length > 0}
            <div class="mb-5">
              <h2 class="mb-2 text-xs font-medium uppercase tracking-wider text-zinc-400">
                Çalma Listeleri (Yeni Sekmede Aç)
              </h2>
              <div class="grid gap-2 sm:grid-cols-3">
                {#each spotifyStore.searchResults.playlists.slice(0, 6) as pl (pl.id)}
                  <button
                    type="button"
                    onclick={() => tabsStore.openPlaylistTab(pl)}
                    class="flex items-center gap-2.5 rounded-lg border border-white/8 bg-white/[0.03] p-2.5 text-left hover:bg-white/[0.07]"
                  >
                    {#if pl.imageUrl}
                      <img src={pl.imageUrl} alt={pl.name} class="h-10 w-10 rounded object-cover" />
                    {:else}
                      <div class="h-10 w-10 rounded bg-white/10"></div>
                    {/if}
                    <div class="min-w-0">
                      <div class="truncate text-xs font-medium text-white">{pl.name}</div>
                      <div class="truncate text-[11px] text-zinc-400">{pl.ownerName}</div>
                    </div>
                  </button>
                {/each}
              </div>
            </div>
          {/if}

          <TrackList
            tracks={spotifyStore.searchResults.tracks}
            emptyText="Aramak istediğin parçayı veya sanatçıyı yukarıya yaz."
          />
        {:else if tabsStore.activeTab?.kind === "settings"}
          <div class="max-w-xl space-y-5">
            <h1 class="text-2xl font-semibold text-white">Ayarlar</h1>

            <div class="rounded-xl border border-white/8 bg-white/[0.03] p-4 text-xs">
              <div class="font-medium text-white">Yerel SQLite Önbelleği</div>
              <div class="mt-2 space-y-1 text-zinc-400">
                <div>Kayıtlı Yanıt: <strong class="text-zinc-200">{spotifyStore.cacheStats?.cachedEntries ?? 0}</strong></div>
                <div>Boyut: <strong class="text-zinc-200">{formatBytes(spotifyStore.cacheStats?.dbSizeBytes ?? 0)}</strong></div>
                <div class="truncate">Konum: <code class="text-zinc-300">{spotifyStore.cacheStats?.dbPath ?? "-"}</code></div>
              </div>
              <button
                type="button"
                onclick={() => spotifyStore.purgeCache()}
                class="mt-3 rounded-md border border-white/12 px-3 py-1.5 text-xs text-zinc-200 hover:bg-white/8"
              >
                Önbelleği Temizle
              </button>
            </div>

            {#if spotifyStore.isAuthenticated}
              <div class="rounded-xl border border-white/8 bg-white/[0.03] p-4 text-xs">
                <div class="flex items-center justify-between">
                  <div class="font-medium text-white">Yerel Rust Ses Motoru (librespot 0.8)</div>
                  <span
                    class="rounded-full px-2 py-0.5 text-[10px] font-medium {spotifyStore.localEngine?.running
                      ? 'bg-emerald-500/20 text-emerald-300'
                      : 'bg-zinc-700/60 text-zinc-300'}"
                  >
                    {spotifyStore.localEngine?.running ? "Aktif" : "Kapalı"}
                  </span>
                </div>
                <p class="mt-1 text-zinc-400">
                  Resmi Spotify uygulaması kapalıyken bile müziği doğrudan Spox üzerinden düşük RAM/CPU ile çalar
                  (Spotify Premium gerektirir).
                </p>
                {#if spotifyStore.localEngine?.lastError}
                  <div class="mt-2 rounded border border-amber-500/30 bg-amber-500/10 px-2.5 py-1.5 text-amber-200">
                    {spotifyStore.localEngine.lastError}
                  </div>
                {/if}
                <div class="mt-3 flex gap-2">
                  {#if spotifyStore.localEngine?.running}
                    <button
                      type="button"
                      disabled={spotifyStore.localEngineBusy}
                      onclick={() => spotifyStore.activateLocalAudio()}
                      class="rounded-md bg-emerald-500/20 px-3 py-1.5 text-emerald-300 hover:bg-emerald-500/30 disabled:opacity-50"
                    >
                      Spox Cihazını Etkinleştir
                    </button>
                    <button
                      type="button"
                      disabled={spotifyStore.localEngineBusy}
                      onclick={() => spotifyStore.stopLocalAudio()}
                      class="rounded-md border border-white/12 px-3 py-1.5 text-zinc-300 hover:bg-white/8 disabled:opacity-50"
                    >
                      Motoru Durdur
                    </button>
                  {:else}
                    <button
                      type="button"
                      disabled={spotifyStore.localEngineBusy}
                      onclick={() => spotifyStore.startLocalAudio()}
                      class="rounded-md bg-emerald-400 px-3 py-1.5 font-medium text-black hover:bg-emerald-300 disabled:opacity-50"
                    >
                      {spotifyStore.localEngineBusy ? "Başlatılıyor..." : "Yerel Motoru Başlat"}
                    </button>
                  {/if}
                </div>
              </div>

              <div class="rounded-xl border border-white/8 bg-white/[0.03] p-4 text-xs">
                <div class="font-medium text-white">Spotify Hesabı</div>
                <div class="mt-1 text-zinc-400">
                  {spotifyStore.user?.displayName} ({spotifyStore.user?.product ?? "standart"})
                </div>
                <button
                  type="button"
                  onclick={() => spotifyStore.logout()}
                  class="mt-3 rounded-md border border-red-500/40 bg-red-500/10 px-3 py-1.5 text-xs text-red-300 hover:bg-red-500/20"
                >
                  Çıkış Yap ve Token'ları Sil
                </button>
              </div>
            {/if}
          </div>
        {:else}
          <div class="mb-6 flex items-center justify-between">
            <div>
              <p class="text-xs uppercase tracking-widest text-emerald-400">
                Hoş geldin, {spotifyStore.user?.displayName ?? "Spox"}
              </p>
              <h1 class="mt-1 text-2xl font-semibold text-white">Ana Sayfa</h1>
            </div>

            {#if appState.layout === "zen"}
              <button
                type="button"
                onclick={() => appState.setLayout("classic")}
                class="rounded-md border border-white/12 px-3 py-1.5 text-xs text-zinc-300 hover:bg-white/8"
              >
                Zen Modundan Çık
              </button>
            {/if}
          </div>

          <div class="mb-6 grid gap-3 sm:grid-cols-3">
            <div class="rounded-lg border border-white/8 bg-white/[0.03] p-4">
              <div class="text-xs text-zinc-400">Ses Motoru</div>
              <div class="mt-1 flex items-center gap-2 text-sm font-medium text-white">
                <span
                  class="inline-block h-2 w-2 rounded-full {spotifyStore.localEngine?.running
                    ? 'bg-emerald-400'
                    : 'bg-zinc-500'}"
                ></span>
                <span>
                  {spotifyStore.localEngine?.running
                    ? "librespot 0.8 (Yerel Aktif)"
                    : (health?.audioEngine ?? "librespot 0.8 + Spotify Connect")}
                </span>
              </div>
            </div>
            <div class="rounded-lg border border-white/8 bg-white/[0.03] p-4">
              <div class="text-xs text-zinc-400">SQLite Önbellek</div>
              <div class="mt-1 text-sm font-medium text-emerald-400">
                {spotifyStore.cacheStats?.cachedEntries ?? 0} kayıt ({formatBytes(
                  spotifyStore.cacheStats?.dbSizeBytes ?? 0
                )})
              </div>
            </div>
            <div class="rounded-lg border border-white/8 bg-white/[0.03] p-4">
              <div class="text-xs text-zinc-400">Aktif Cihaz</div>
              <div class="mt-1 truncate text-sm font-medium text-white">
                {spotifyStore.playback?.device?.name ?? "Cihaz seçilmedi"}
              </div>
            </div>
          </div>

          <h2 class="mb-3 text-xs font-medium uppercase tracking-wider text-zinc-400">
            Hızlı Erişim • Çalma Listelerin
          </h2>
          <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {#each spotifyStore.playlists.slice(0, 6) as pl (pl.id)}
              <button
                type="button"
                onclick={() => tabsStore.openPlaylistTab(pl)}
                class="flex items-center gap-3 rounded-xl border border-white/8 bg-white/[0.03] p-3 text-left transition-colors hover:bg-white/[0.07]"
              >
                {#if pl.imageUrl}
                  <img
                    src={pl.imageUrl}
                    alt={pl.name}
                    loading="lazy"
                    decoding="async"
                    class="h-12 w-12 shrink-0 rounded-lg object-cover"
                  />
                {:else}
                  <div class="h-12 w-12 shrink-0 rounded-lg bg-emerald-500/20"></div>
                {/if}
                <div class="min-w-0">
                  <div class="truncate text-sm font-medium text-white">{pl.name}</div>
                  <div class="truncate text-xs text-zinc-400">{pl.trackCount} parça</div>
                </div>
              </button>
            {/each}
          </div>
        {/if}
      </section>

      {#if tabsStore.splitTab}
        <section class="flex w-80 shrink-0 flex-col rounded-xl border border-white/8 bg-[#12141b]/75 p-5">
          <div class="mb-3 flex items-center justify-between">
            <h2 class="text-sm font-medium text-white">{tabsStore.splitTab.title}</h2>
            <button
              type="button"
              onclick={() => tabsStore.toggleSplit()}
              class="rounded px-1.5 py-0.5 text-xs text-zinc-400 hover:bg-white/10 hover:text-white"
            >
              ×
            </button>
          </div>
          <p class="text-xs leading-relaxed text-zinc-400">
            Split-View paneli aktif. Faz 2 &amp; 4 ile burada senkronize LRCLIB şarkı sözleri, çalma sırası (Queue)
            veya ikinci bir çalma listesi görüntülenecek.
          </p>
        </section>
      {/if}
    </main>
  </div>

  {#if appState.playerPosition === "bottom"}
    {@render playerBar()}
  {/if}
</div>

<CommandPalette />

{#snippet playerBar()}
  {@const currentTrack = spotifyStore.playback?.track}
  {@const activeDevice = spotifyStore.playback?.device}
  <footer class="relative flex h-16 items-center justify-between border-t border-white/8 bg-[#0e1015]/95 px-4">
    <div class="flex min-w-0 flex-1 items-center gap-3">
      {#if currentTrack?.albumImageUrl}
        <img
          src={currentTrack.albumImageUrl}
          alt={currentTrack.albumName}
          class="h-10 w-10 shrink-0 rounded-md object-cover ring-1 ring-white/10"
        />
      {:else}
        <div class="h-10 w-10 shrink-0 rounded-md bg-gradient-to-br from-emerald-500/40 to-teal-900/60 ring-1 ring-white/10"></div>
      {/if}
      <div class="min-w-0">
        <div class="truncate text-xs font-medium text-white">
          {currentTrack?.name ?? "Henüz bir parça çalmıyor"}
        </div>
        <div class="truncate text-[11px] text-zinc-400">
          {currentTrack ? currentTrack.artists.join(", ") : "Spox • Spotify Connect hazır"}
        </div>
      </div>
    </div>

    <div class="flex flex-col items-center gap-1">
      <div class="flex items-center gap-2.5">
        <button
          type="button"
          onclick={() => spotifyStore.previous()}
          class="rounded-md px-2 py-1 text-xs text-zinc-400 hover:bg-white/8 hover:text-white"
          aria-label="Önceki parça"
        >
          ⏮
        </button>
        <button
          type="button"
          onclick={() => (spotifyStore.isAuthenticated ? spotifyStore.togglePlayPause() : appState.togglePlayback())}
          class="flex h-8 w-8 items-center justify-center rounded-full bg-emerald-400 text-xs font-bold text-black hover:bg-emerald-300"
          aria-label="Oynat / Duraklat"
        >
          {(spotifyStore.isAuthenticated ? spotifyStore.playback?.isPlaying : appState.isPlaying)
            ? "❚❚"
            : "▶"}
        </button>
        <button
          type="button"
          onclick={() => spotifyStore.next()}
          class="rounded-md px-2 py-1 text-xs text-zinc-400 hover:bg-white/8 hover:text-white"
          aria-label="Sonraki parça"
        >
          ⏭
        </button>
      </div>

      {#if currentTrack && spotifyStore.localEngine?.running}
        <input
          type="range"
          min="0"
          max={currentTrack.durationMs}
          value={spotifyStore.playback?.progressMs ?? 0}
          onchange={(e) => spotifyStore.seekTo(Number((e.currentTarget as HTMLInputElement).value))}
          class="h-1 w-48 cursor-pointer accent-emerald-400 sm:w-64"
          aria-label="Parça konumu"
        />
      {/if}
    </div>

    <div class="flex flex-1 items-center justify-end gap-2 text-[11px] text-zinc-400">
      {#if spotifyStore.isAuthenticated}
        <div class="relative">
          <button
            type="button"
            onclick={() => (devicesMenuOpen = !devicesMenuOpen)}
            class="rounded border border-white/10 px-2 py-1 hover:bg-white/6 hover:text-zinc-200"
            title="Spotify Connect Cihazları"
          >
            Cihaz: {activeDevice?.name ?? "Seç"}
          </button>

          {#if devicesMenuOpen}
            <div class="absolute right-0 bottom-10 z-40 w-56 rounded-xl border border-white/12 bg-[#14171f] p-2 shadow-2xl">
              <div class="mb-1.5 px-2 text-[10px] font-medium uppercase tracking-wider text-zinc-500">
                Spotify Connect Cihazları
              </div>
              <button
                type="button"
                onclick={() => {
                  void spotifyStore.activateLocalAudio();
                  devicesMenuOpen = false;
                }}
                class="mb-1 flex w-full items-center justify-between rounded-lg border border-emerald-500/25 bg-emerald-500/10 px-2 py-1.5 text-left text-xs text-emerald-300 hover:bg-emerald-500/20"
              >
                <span class="truncate">Spox (Yerel Motor)</span>
                <span class="text-[10px]">{spotifyStore.localEngine?.running ? "Aktif" : "Başlat"}</span>
              </button>
              {#each spotifyStore.devices as dev (dev.id ?? dev.name)}
                <button
                  type="button"
                  onclick={() => {
                    if (dev.id) void spotifyStore.selectDevice(dev.id);
                    devicesMenuOpen = false;
                  }}
                  class="flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-left text-xs hover:bg-white/8 {dev.isActive
                    ? 'text-emerald-400'
                    : 'text-zinc-300'}"
                >
                  <span class="truncate">{dev.name}</span>
                  <span class="text-[10px] text-zinc-500">{dev.deviceType}</span>
                </button>
              {:else}
                <div class="px-2 py-2 text-xs text-zinc-500">Aktif Spotify cihazı bulunamadı.</div>
              {/each}
            </div>
          {/if}
        </div>

        <input
          type="range"
          min="0"
          max="100"
          value={activeDevice?.volumePercent ?? 70}
          onchange={(e) => spotifyStore.changeVolume(Number((e.currentTarget as HTMLInputElement).value))}
          class="hidden w-20 accent-emerald-400 md:block"
          aria-label="Ses seviyesi"
        />
      {/if}

      <button
        type="button"
        onclick={() => appState.togglePlayerPosition()}
        class="rounded border border-white/10 px-2 py-1 hover:bg-white/6 hover:text-zinc-200"
        title="Oynatıcı çubuğunu üste/alta taşı"
      >
        {appState.playerPosition === "bottom" ? "Alt" : "Üst"}
      </button>
    </div>
  </footer>
{/snippet}
