<script lang="ts">
  import { tabsStore } from "../stores/tabs.svelte";
  import { appState } from "../stores/app.svelte";

  function addQuickTab() {
    const num = tabsStore.tabs.length + 1;
    tabsStore.openTab({
      id: `playlist-${num}`,
      title: `Çalma Listesi #${num}`,
      kind: "playlist",
      subtitle: "Yeni Sekme",
    });
  }
</script>

<header class="flex h-11 items-center gap-1.5 border-b border-white/8 bg-[#0e1015]/90 px-3">
  <div class="mr-2 flex items-center gap-2 font-semibold tracking-tight text-emerald-400">
    <span class="inline-block h-2.5 w-2.5 rounded-full bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.7)]"></span>
    <span class="text-sm">Spox</span>
  </div>

  <div class="flex flex-1 items-center gap-1 overflow-x-auto">
    {#each tabsStore.tabs as tab (tab.id)}
      {@const isActive = tabsStore.activeTabId === tab.id}
      {@const isSplit = tabsStore.splitTabId === tab.id}
      <div
        role="tab"
        tabindex="0"
        aria-selected={isActive}
        onclick={() => (tabsStore.activeTabId = tab.id)}
        onkeydown={(e) => e.key === "Enter" && (tabsStore.activeTabId = tab.id)}
        ondblclick={() => tabsStore.togglePin(tab.id)}
        class="group flex max-w-44 cursor-pointer items-center gap-1.5 rounded-md px-2.5 py-1 text-xs transition-colors {isActive
          ? 'bg-white/12 text-white'
          : isSplit
            ? 'bg-emerald-500/15 text-emerald-200'
            : 'text-zinc-400 hover:bg-white/6 hover:text-zinc-200'}"
        title="Çift tıkla: Sabitle / Kaldır"
      >
        {#if tab.pinned}
          <span class="text-[10px] text-emerald-400" aria-label="Sabitlenmiş">●</span>
        {/if}
        <span class="truncate">{tab.title}</span>
        {#if !tab.pinned}
          <button
            type="button"
            onclick={(e) => {
              e.stopPropagation();
              tabsStore.closeTab(tab.id);
            }}
            class="ml-0.5 rounded px-1 text-zinc-500 opacity-0 hover:bg-white/10 hover:text-white group-hover:opacity-100"
            aria-label="Sekmeyi kapat"
          >
            ×
          </button>
        {/if}
      </div>
    {/each}

    <button
      type="button"
      onclick={addQuickTab}
      class="flex h-6 w-6 items-center justify-center rounded-md text-sm text-zinc-400 hover:bg-white/8 hover:text-white"
      title="Yeni sekme aç"
    >
      +
    </button>
  </div>

  <div class="flex items-center gap-1.5 text-xs">
    <button
      type="button"
      onclick={() => tabsStore.toggleSplit()}
      class="rounded-md border px-2 py-1 transition-colors {tabsStore.splitTabId
        ? 'border-emerald-500/50 bg-emerald-500/15 text-emerald-300'
        : 'border-white/10 text-zinc-400 hover:bg-white/6 hover:text-zinc-200'}"
      title="Split-View aç/kapat"
    >
      Split
    </button>

    <button
      type="button"
      onclick={() => appState.toggleEcoMode()}
      class="rounded-md border px-2 py-1 transition-colors {appState.ecoMode
        ? 'border-amber-500/50 bg-amber-500/15 text-amber-300'
        : 'border-white/10 text-zinc-400 hover:bg-white/6 hover:text-zinc-200'}"
      title="Eco / Güç Tasarrufu Modu"
    >
      {appState.ecoMode ? "Eco: Açık" : "Eco"}
    </button>

    <button
      type="button"
      onclick={() => appState.toggleCommandPalette()}
      class="rounded-md border border-white/10 bg-white/5 px-2 py-1 text-zinc-400 hover:bg-white/10 hover:text-zinc-200"
      title="Komut Paleti (Ctrl+K)"
    >
      Ctrl+K
    </button>
  </div>
</header>
