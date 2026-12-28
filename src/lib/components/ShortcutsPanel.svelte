<script lang="ts">
  import { locale, t } from "../i18n";
  import { onMount } from "svelte";
  import { BUTTON } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import {
    DEFAULT_GLOBAL_SHORTCUTS,
    getGlobalShortcuts,
    setGlobalShortcuts,
    type GlobalShortcutsConfig,
    type GlobalShortcutsState,
  } from "../ipc/commands";
  import {
    keyCaps,
    keysOf,
    resetShortcut,
    saveShortcut,
    SHORTCUTS,
    shortcutUsing,
    type ShortcutId,
  } from "../shortcuts";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";
  import SettingRow from "./SettingRow.svelte";
  import ShortcutRow from "./ShortcutRow.svelte";
  import Toggle from "./Toggle.svelte";

  type GlobalKey = Exclude<keyof GlobalShortcutsConfig, "enabled">;

  const EVERYWHERE: { key: GlobalKey; label: string }[] = [
    { key: "playPause", label: t("Oynat / duraklat") },
    { key: "nextTrack", label: t("Sonraki şarkı") },
    { key: "prevTrack", label: t("Önceki şarkı") },
    { key: "volumeUp", label: t("Sesi artır") },
    { key: "volumeDown", label: t("Sesi azalt") },
    { key: "mute", label: t("Sessize al / sesi aç") },
    { key: "like", label: t("Çalan şarkıyı beğen") },
    { key: "miniPlayer", label: t("Mini oynatıcı") },
    { key: "showWindow", label: t("Spox'u öne getir") },
  ];
  const GROUPS = [...new Set(SHORTCUTS.map((s) => s.group))];

  let query = $state("");
  let config = $state.raw<GlobalShortcutsState>({ ...DEFAULT_GLOBAL_SHORTCUTS, taken: [] });
  let saving = $state(false);
  let errorText = $state<string | null>(null);

  const wanted = $derived(query.trim().toLocaleLowerCase(locale));
  const anyChanged = $derived(Object.keys(appState.shortcutKeys).length > 0);

  onMount(() => {
    void getGlobalShortcuts().then((saved) => (config = saved));
  });

  function isWanted(label: string, combos: readonly string[]) {
    if (!wanted) return true;
    const text = [label, ...combos.map((combo) => keyCaps(combo).join("+"))].join(" ");
    return text.toLocaleLowerCase(locale).includes(wanted);
  }

  const groups = $derived(
    GROUPS.map((title) => ({
      title,
      items: SHORTCUTS.filter((s) => s.group === title && isWanted(s.label, keysOf(s.id))),
    })).filter((group) => group.items.length > 0)
  );
  const everywhere = $derived(EVERYWHERE.filter(({ key, label }) => isWanted(label, [config[key]])));

  const labelOf = (id: ShortcutId) => SHORTCUTS.find((s) => s.id === id)!.label;

  async function save(next: GlobalShortcutsConfig) {
    saving = true;
    errorText = null;
    try {
      config = await setGlobalShortcuts(next);
    } catch (err) {
      errorText = errorMessage(err);
    } finally {
      saving = false;
    }
  }

  function saveEverywhere(key: GlobalKey, combo: string) {
    const next = { ...config, [key]: combo };
    for (const other of EVERYWHERE) {
      if (combo && other.key !== key && next[other.key] === combo) next[other.key] = "";
    }
    void save(next);
  }

  function resetAll() {
    const before = appState.shortcutKeys;
    appState.resetShortcuts();
    spotifyStore.showToast(t("Kısayollar ilk haline döndü"), {
      label: t("Geri al"),
      run: () => appState.resetShortcuts(before),
    });
  }
</script>

<div class="flex items-center gap-2 py-3.5">
  <div class="relative min-w-0 flex-1">
    <span class="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-[#787d89]">
      <Icon name="search" size={14} />
    </span>
    <input
      type="text"
      bind:value={query}
      placeholder={t("Kısayol ya da tuş ara")}
      aria-label={t("Kısayol ara")}
      class="w-full rounded-xl bg-white/[0.05] py-2 pr-3 pl-9 text-[13px] text-[#eceef2] placeholder-[#656a75] ring-1 ring-white/[0.07] outline-none focus:ring-white/20"
    />
  </div>
  <button type="button" class={BUTTON} disabled={!anyChanged} onclick={resetAll}>{t("Tümünü sıfırla")}</button>
</div>

{#each groups as group (group.title)}
  <section class="py-4">
    <h2 class="mb-1.5 px-3 text-[13px] font-semibold text-[#eceef2]">{group.title}</h2>
    {#each group.items as item (item.id)}
      <ShortcutRow
        label={item.label}
        combo={keysOf(item.id)[0] ?? ""}
        changed={appState.shortcutKeys[item.id] !== undefined}
        usedBy={(combo) => {
          const other = shortcutUsing(combo, item.id);
          return other && labelOf(other);
        }}
        onSave={(combo) => saveShortcut(item.id, combo)}
        onReset={() => resetShortcut(item.id)}
      />
    {/each}
  </section>
{/each}

{#if everywhere.length > 0}
  <SettingRow
    title={t("Her yerde çalışan kısayollar")}
    hint={t("Oyundayken ya da başka bir programdayken de çalışır.")}
    error={errorText}
  >
    <Toggle
      checked={config.enabled}
      label={t("Her yerde çalışan kısayollar")}
      disabled={saving}
      onToggle={() => void save({ ...config, enabled: !config.enabled })}
    />
    {#snippet more()}
      {#if config.enabled || wanted}
        <div class="spox-view-enter mt-3">
          {#each everywhere as { key, label } (key)}
            <ShortcutRow
              {label}
              combo={config[key]}
              everywhere
              taken={config.taken.includes(config[key])}
              disabled={saving}
              changed={config[key] !== DEFAULT_GLOBAL_SHORTCUTS[key]}
              usedBy={(combo) =>
                EVERYWHERE.find((other) => other.key !== key && config[other.key] === combo)?.label ?? null}
              onSave={(combo) => saveEverywhere(key, combo)}
              onReset={() => saveEverywhere(key, DEFAULT_GLOBAL_SHORTCUTS[key])}
            />
          {/each}
        </div>
      {/if}
    {/snippet}
  </SettingRow>
{/if}

{#if groups.length === 0 && everywhere.length === 0}
  <p class="py-8 text-center text-[13px] text-[#787d89]">{t("“{0}” ile eşleşen kısayol yok.", query.trim())}</p>
{/if}
