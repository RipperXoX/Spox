<script lang="ts">
  import { onMount } from "svelte";
  import TabBar from "./lib/components/TabBar.svelte";
  import CommandPalette from "./lib/components/CommandPalette.svelte";
  import { appState, type LayoutProfile } from "./lib/stores/app.svelte";
  import { tabsStore } from "./lib/stores/tabs.svelte";
  import { getSystemHealth, type SystemHealth } from "./lib/ipc/commands";

  let health = $state<SystemHealth | null>(null);

  const layouts: { id: LayoutProfile; label: string }[] = [
    { id: "classic", label: "Klasik" },
    { id: "compact", label: "Kompakt" },
    { id: "zen", label: "Odak / Zen" },
  ];

  onMount(() => {
    void getSystemHealth().then((res) => {
      health = res;
      if (res.onBattery) {
        appState.ecoMode = true;
      }
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        appState.toggleCommandPalette();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });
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
          : 'w-56'}"
      >
        <div class="mb-3 text-[11px] font-medium uppercase tracking-wider text-zinc-500">
          {appState.layout === "compact" ? "Lib" : "Kitaplık"}
        </div>

        <nav class="flex flex-col gap-1">
          {#each tabsStore.tabs as tab (tab.id)}
            <button
              type="button"
              onclick={() => (tabsStore.activeTabId = tab.id)}
              class="flex items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs transition-colors {tabsStore.activeTabId ===
              tab.id
                ? 'bg-white/10 text-white'
                : 'text-zinc-400 hover:bg-white/5 hover:text-zinc-200'}"
              title={tab.title}
            >
              <span class="h-2 w-2 shrink-0 rounded-full bg-emerald-400/70"></span>
              {#if appState.layout !== "compact"}
                <span class="truncate">{tab.title}</span>
              {/if}
            </button>
          {/each}
        </nav>

        {#if appState.layout !== "compact"}
          <div class="mt-auto rounded-lg border border-white/8 bg-white/[0.03] p-2.5 text-[11px] text-zinc-400">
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
        <div class="mb-6 flex items-center justify-between">
          <div>
            <p class="text-xs uppercase tracking-widest text-emerald-400">Faz 0 • Spox İskeleti</p>
            <h1 class="mt-1 text-2xl font-semibold text-white">
              {tabsStore.activeTab?.title ?? "Spox"}
            </h1>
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

        <div class="grid gap-3 sm:grid-cols-3">
          <div class="rounded-lg border border-white/8 bg-white/[0.03] p-4">
            <div class="text-xs text-zinc-400">Ses Motoru</div>
            <div class="mt-1 text-sm font-medium text-white">
              {health?.audioEngine ?? "librespot (hazırlanıyor)"}
            </div>
          </div>
          <div class="rounded-lg border border-white/8 bg-white/[0.03] p-4">
            <div class="text-xs text-zinc-400">Eco Tray Mode</div>
            <div class="mt-1 text-sm font-medium text-emerald-400">
              {health?.ecoTrayEnabled ? "Aktif (~15-25 MB)" : "Hazır"}
            </div>
          </div>
          <div class="rounded-lg border border-white/8 bg-white/[0.03] p-4">
            <div class="text-xs text-zinc-400">Aktif Yerleşim</div>
            <div class="mt-1 text-sm font-medium capitalize text-white">{appState.layout}</div>
          </div>
        </div>

        <div class="mt-6 rounded-lg border border-dashed border-white/10 p-5 text-xs leading-relaxed text-zinc-400">
          Spox çekirdeği hazır. Faz 1'de Spotify OAuth 2.0 (PKCE) girişi, <code>librespot</code> yerel oynatıcı ve SQLite
          önbellek katmanı bağlanacak. Üst çubuktan yeni sekme açabilir, sekmeye çift tıklayarak sabitleyebilir,
          <strong class="text-zinc-200">Split</strong> veya <strong class="text-zinc-200">Ctrl+K</strong> ile komut
          paletini test edebilirsin.
        </div>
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
  <footer class="flex h-16 items-center justify-between border-t border-white/8 bg-[#0e1015]/95 px-4">
    <div class="flex items-center gap-3">
      <div class="h-10 w-10 rounded-md bg-gradient-to-br from-emerald-500/40 to-teal-900/60 ring-1 ring-white/10"></div>
      <div>
        <div class="text-xs font-medium text-white">Henüz bir parça çalmıyor</div>
        <div class="text-[11px] text-zinc-400">Spox • librespot hazır</div>
      </div>
    </div>

    <div class="flex items-center gap-3">
      <button
        type="button"
        onclick={() => appState.togglePlayback()}
        class="flex h-9 w-9 items-center justify-center rounded-full bg-emerald-400 text-sm font-bold text-black hover:bg-emerald-300"
        aria-label="Oynat / Duraklat"
      >
        {appState.isPlaying ? "❚❚" : "▶"}
      </button>
    </div>

    <div class="flex items-center gap-2 text-[11px] text-zinc-400">
      <button
        type="button"
        onclick={() => appState.togglePlayerPosition()}
        class="rounded border border-white/10 px-2 py-1 hover:bg-white/6 hover:text-zinc-200"
        title="Oynatıcı çubuğunu üste/alta taşı"
      >
        Konum: {appState.playerPosition === "bottom" ? "Alt" : "Üst"}
      </button>
    </div>
  </footer>
{/snippet}
