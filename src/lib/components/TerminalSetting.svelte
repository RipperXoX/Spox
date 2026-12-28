<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import { isTerminalCommandSet, setTerminalCommand } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { spotifyStore } from "../stores/spotify.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";

  const COMMANDS = [
    ["spox play-pause", t("Oynat veya duraklat")],
    ["spox next", t("Sonraki şarkı (previous: önceki)")],
    ["spox volume 40", t("Sesi ayarla (+5 ve -5 de olur)")],
    ["spox mute", t("Sessize al veya sesi aç")],
    ["spox like", t("Çalan şarkıyı beğen")],
    ["spox now-playing", t("Çalan şarkıyı yaz")],
    [t("spox <bağlantı>"), t("Spotify bağlantısını çal")],
  ];

  let enabled = $state(false);
  let busy = $state(false);

  onMount(() => void isTerminalCommandSet().then((set) => (enabled = set)));

  async function toggle() {
    busy = true;
    try {
      enabled = await setTerminalCommand(!enabled);
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    } finally {
      busy = false;
    }
  }
</script>

<SettingRow
  title={t("Terminal komutu")}
  hint={t("Spox'u terminalden, bir betikten veya Stream Deck gibi bir araçtan yönetmek için. Yeni açılan terminallerde çalışır.")}
>
  <Toggle checked={enabled} label={t("Terminal komutu")} disabled={busy} onToggle={() => void toggle()} />
  {#snippet more()}
    {#if enabled}
      <dl class="spox-view-enter mt-3 grid grid-cols-[auto_1fr] gap-x-5 gap-y-1.5 rounded-xl bg-white/[0.04] p-3 text-[11.5px]">
        {#each COMMANDS as [command, what] (command)}
          <dt class="font-mono text-[#d8dce3]">{command}</dt>
          <dd class="text-[#8e939f]">{what}</dd>
        {/each}
      </dl>
    {/if}
  {/snippet}
</SettingRow>
