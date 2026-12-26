<script lang="ts">
  import { onMount } from "svelte";
  import {
    getGlobalShortcuts,
    setGlobalShortcuts,
    type GlobalShortcutsConfig,
  } from "../ipc/commands";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";

  const FIELDS = [
    { key: "playPause", label: "Oynat / duraklat" },
    { key: "nextTrack", label: "Sonraki şarkı" },
    { key: "prevTrack", label: "Önceki şarkı" },
    { key: "miniPlayer", label: "Mini oynatıcı" },
  ] as const;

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
    await save({ ...config, enabled: true });
  }
</script>

<SettingRow
  title="Her yerde çalışan kısayollar"
  hint="Başka bir uygulamadayken de müziği klavyeden yönet."
  error={errorText}
>
  <Toggle
    checked={config.enabled}
    label="Her yerde çalışan kısayollar"
    disabled={saving}
    onToggle={() => void toggleEnabled()}
  />
  {#snippet more()}
    <!-- Also shown when turning them on fails, to change the one that is taken. -->
    {#if config.enabled || errorText}
      <form onsubmit={handleSubmit} class="spox-view-enter mt-3">
        <div class="grid gap-2.5 sm:grid-cols-2">
          {#each FIELDS as field (field.key)}
            <label class="space-y-1">
              <span class="text-[11px] text-[#7d828e]">{field.label}</span>
              <input
                type="text"
                bind:value={config[field.key]}
                class="w-full rounded-lg bg-white/[0.05] px-2.5 py-1.5 text-xs text-[#eceef2] ring-1 ring-white/[0.07] outline-none focus:ring-white/20"
              />
            </label>
          {/each}
        </div>
        <div class="mt-3 flex items-center justify-between">
          <span class="text-[11px] text-[#787d89]">Örnek: Ctrl+Alt+Space</span>
          <button
            type="submit"
            disabled={saving}
            class="rounded-xl bg-white/[0.08] px-3 py-1.5 text-xs font-medium text-[#d8dce3] transition-colors hover:bg-white/[0.1] disabled:opacity-50"
          >
            {savedFeedback ? "Kaydedildi" : saving ? "Kaydediliyor..." : "Kaydet"}
          </button>
        </div>
      </form>
    {/if}
  {/snippet}
</SettingRow>
