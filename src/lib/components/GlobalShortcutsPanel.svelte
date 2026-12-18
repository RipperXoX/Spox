<script lang="ts">
  import { onMount } from "svelte";
  import {
    getGlobalShortcuts,
    setGlobalShortcuts,
    type GlobalShortcutsConfig,
  } from "../ipc/commands";

  let config = $state<GlobalShortcutsConfig>({
    enabled: false,
    playPause: "Ctrl+Alt+Space",
    nextTrack: "Ctrl+Alt+Right",
    prevTrack: "Ctrl+Alt+Left",
    miniPlayer: "Ctrl+Alt+M",
  });
  let saving = $state(false);
  let savedFeedback = $state(false);
  let errorText = $state<string | null>(null);

  onMount(() => {
    void getGlobalShortcuts().then((res) => {
      config = res;
    });
  });

  async function save(next: GlobalShortcutsConfig) {
    saving = true;
    errorText = null;
    savedFeedback = false;
    try {
      config = await setGlobalShortcuts(next);
      savedFeedback = true;
      setTimeout(() => (savedFeedback = false), 1500);
    } catch (err) {
      errorText = String(err);
    } finally {
      saving = false;
    }
  }

  async function toggleEnabled() {
    await save({ ...config, enabled: !config.enabled });
  }

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    await save({ ...config });
  }
</script>

<form
  onsubmit={handleSubmit}
  class="rounded-2xl bg-[#15161a] p-4 ring-1 ring-white/[0.05]"
>
  <div class="flex items-center justify-between gap-4">
    <div>
      <div class="text-[13px] text-[#eceef2]">Global Kısayollar</div>
      <div class="text-[11.5px] text-[#787d89]">
        Spox arka planda veya Eco Tray modundayken bile çalışan sistem geneli kısayollar.
      </div>
    </div>
    <button
      type="button"
      disabled={saving}
      onclick={toggleEnabled}
      class="rounded-xl px-3 py-1.5 text-xs transition-colors {config.enabled
        ? 'bg-[#252822] text-[#b8d4a3]'
        : 'bg-white/[0.06] text-[#c5c9d2] hover:bg-white/[0.1]'}"
    >
      {config.enabled ? "Açık" : "Kapalı"}
    </button>
  </div>

  <div class="mt-3.5 grid gap-2.5 sm:grid-cols-2 {config.enabled ? '' : 'opacity-55'}">
    <label class="space-y-1">
      <span class="text-[11px] text-[#7d828e]">Oynat / Duraklat</span>
      <input
        type="text"
        bind:value={config.playPause}
        class="w-full rounded-lg bg-[#111214] px-2.5 py-1.5 text-xs text-[#eceef2] ring-1 ring-white/[0.07] outline-none focus:ring-white/20"
      />
    </label>
    <label class="space-y-1">
      <span class="text-[11px] text-[#7d828e]">Sonraki Parça</span>
      <input
        type="text"
        bind:value={config.nextTrack}
        class="w-full rounded-lg bg-[#111214] px-2.5 py-1.5 text-xs text-[#eceef2] ring-1 ring-white/[0.07] outline-none focus:ring-white/20"
      />
    </label>
    <label class="space-y-1">
      <span class="text-[11px] text-[#7d828e]">Önceki Parça</span>
      <input
        type="text"
        bind:value={config.prevTrack}
        class="w-full rounded-lg bg-[#111214] px-2.5 py-1.5 text-xs text-[#eceef2] ring-1 ring-white/[0.07] outline-none focus:ring-white/20"
      />
    </label>
    <label class="space-y-1">
      <span class="text-[11px] text-[#7d828e]">Mini Oynatıcı</span>
      <input
        type="text"
        bind:value={config.miniPlayer}
        class="w-full rounded-lg bg-[#111214] px-2.5 py-1.5 text-xs text-[#eceef2] ring-1 ring-white/[0.07] outline-none focus:ring-white/20"
      />
    </label>
  </div>

  {#if errorText}
    <div class="mt-2.5 text-[11px] text-red-300">{errorText}</div>
  {/if}

  <div class="mt-3 flex items-center justify-between">
    <span class="text-[11px] text-[#6d727e]">Örn: Ctrl+Alt+Space, Ctrl+Shift+Right</span>
    <button
      type="submit"
      disabled={saving}
      class="rounded-xl bg-white/[0.08] px-3 py-1.5 text-xs text-[#eceef2] transition-colors hover:bg-white/[0.12] disabled:opacity-50"
    >
      {savedFeedback ? "Kaydedildi" : saving ? "Kaydediliyor..." : "Kısayolları Uygula"}
    </button>
  </div>
</form>
