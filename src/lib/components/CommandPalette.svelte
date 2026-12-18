<script lang="ts">
  import { appState } from "../stores/app.svelte";
  import { tabsStore } from "../stores/tabs.svelte";

  let query = $state("");

  const actions = [
    { id: "classic", label: "Yerleşim: Klasik", run: () => appState.setLayout("classic") },
    { id: "compact", label: "Yerleşim: Kompakt", run: () => appState.setLayout("compact") },
    { id: "zen", label: "Yerleşim: Odak / Zen", run: () => appState.setLayout("zen") },
    { id: "eco", label: "Eco / Pil Tasarrufu Modunu Değiştir", run: () => appState.toggleEcoMode() },
    { id: "pos", label: "Oynatıcı Çubuğu Konumu (Alt / Üst)", run: () => appState.togglePlayerPosition() },
    { id: "split", label: "Split-View (Şarkı Sözleri) Aç / Kapat", run: () => tabsStore.toggleSplit() },
    {
      id: "settings",
      label: "Ayarlar Sekmesini Aç",
      run: () => tabsStore.openTab({ id: "settings", title: "Ayarlar", kind: "settings" }),
    },
  ];

  const filtered = $derived(
    actions.filter((a) => a.label.toLowerCase().includes(query.trim().toLowerCase()))
  );

  function execute(run: () => void) {
    run();
    query = "";
    appState.commandPaletteOpen = false;
  }
</script>

{#if appState.commandPaletteOpen}
  <div
    class="fixed inset-0 z-50 flex items-start justify-center bg-black/60 pt-24 backdrop-blur-sm"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    onclick={() => (appState.commandPaletteOpen = false)}
    onkeydown={(e) => e.key === "Escape" && (appState.commandPaletteOpen = false)}
  >
    <div
      class="w-full max-w-lg overflow-hidden rounded-xl border border-white/12 bg-[#14171f] shadow-2xl"
      role="presentation"
      onclick={(e) => e.stopPropagation()}
    >
      <div class="border-b border-white/8 px-4 py-3">
        <input
          type="text"
          bind:value={query}
          placeholder="Komut, yerleşim veya sekme ara..."
          class="w-full bg-transparent text-sm text-white placeholder-zinc-500 outline-none"
        />
      </div>
      <ul class="max-h-72 overflow-y-auto p-1.5">
        {#each filtered as action (action.id)}
          <li>
            <button
              type="button"
              onclick={() => execute(action.run)}
              class="flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-sm text-zinc-200 hover:bg-white/8"
            >
              <span>{action.label}</span>
              <span class="text-[11px] text-zinc-500">Enter</span>
            </button>
          </li>
        {:else}
          <li class="px-3 py-4 text-center text-xs text-zinc-500">Eşleşen komut bulunamadı.</li>
        {/each}
      </ul>
    </div>
  </div>
{/if}
