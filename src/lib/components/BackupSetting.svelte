<script lang="ts">
  import { locale, t } from "../i18n";
  import { onMount } from "svelte";
  import {
    getBackedUpPlaylists,
    getPlaylistBackupsEnabled,
    restorePlaylistFile,
    setPlaylistBackupsEnabled,
    type BackedUpPlaylist,
  } from "../ipc/lists";
  import { errorMessage } from "../errorMessage";
  import { appState } from "../stores/app.svelte";
  import { playlistEdits } from "../stores/playlistEdits.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";

  let enabled = $state(true);
  let open = $state(false);
  let lists = $state.raw<BackedUpPlaylist[]>([]);
  let fileInput = $state<HTMLInputElement | null>(null);
  let busy = $state(false);

  onMount(() => {
    void getPlaylistBackupsEnabled().then((on) => (enabled = on));
    void getBackedUpPlaylists().then((found) => (lists = found));
  });

  const isGone = (id: string) => !spotifyStore.playlists.some((p) => p.id === id);

  async function toggle() {
    enabled = !enabled;
    await setPlaylistBackupsEnabled(enabled).catch((err) => {
      enabled = !enabled;
      spotifyStore.showToast(errorMessage(err));
    });
  }

  async function restoreFile(file: File | undefined) {
    if (!file) return;
    busy = true;
    try {
      playlistEdits.restored(await restorePlaylistFile(await file.text()));
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    } finally {
      busy = false;
    }
  }
</script>

<SettingRow
  title={t("Listelerimi yedekle")}
  hint={t("Listelerin değiştikçe bu bilgisayarda bir kopyası tutulur. Eski haline yeni bir liste olarak dönebilirsin.")}
>
  <Toggle checked={enabled} label={t("Listelerimi yedekle")} onToggle={() => void toggle()} />
  {#snippet more()}
    <div class="mt-2 flex flex-wrap items-center gap-x-5 gap-y-1.5 text-[11.5px] font-medium text-mid">
      {#if lists.length > 0}
        <button
          type="button"
          aria-expanded={open}
          onclick={() => (open = !open)}
          class="inline-flex items-center gap-1 transition-colors hover:text-ink"
        >
          {t("Yedeği olan {0} liste", lists.length)}
          <Icon name="chevron-down" size={12} class="transition-transform {open ? 'rotate-180' : ''}" />
        </button>
      {/if}
      <button
        type="button"
        disabled={busy}
        onclick={() => fileInput?.click()}
        class="transition-colors hover:text-ink"
      >
        {busy ? t("Geri yükleniyor...") : t("Dosyadan geri yükle")}
      </button>
    </div>
    <input
      bind:this={fileInput}
      type="file"
      accept=".json,application/json"
      class="hidden"
      onchange={(e) => {
        void restoreFile(e.currentTarget.files?.[0]);
        e.currentTarget.value = "";
      }}
    />
    {#if open}
      <ul class="spox-view-enter mt-2.5 max-h-64 overflow-y-auto rounded-xl bg-white/[0.04] p-1">
        {#each lists as list (list.playlistId)}
          {@const gone = isGone(list.playlistId)}
          <li>
            <button
              type="button"
              onclick={() =>
                (appState.playlistCare = { id: list.playlistId, name: list.name, canEdit: false, gone })}
              class="flex w-full items-center gap-3 rounded-lg px-2.5 py-1.5 text-start text-[12px] transition-colors hover:bg-white/[0.06]"
            >
              <span dir="auto" class="min-w-0 flex-1 truncate text-soft">{list.name}</span>
              {#if gone}<span class="shrink-0 text-amber-300">{t("Silinmiş")}</span>{/if}
              <span class="shrink-0 text-muted">
                {t("{0} şarkı · {1}", list.count, new Date(list.takenAt * 1000).toLocaleDateString(locale))}
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/snippet}
</SettingRow>
