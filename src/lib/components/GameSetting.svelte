<script lang="ts">
  import { percent, t } from "../i18n";
  import { onMount } from "svelte";
  import { getGameMode, setGameMode, type GameMode } from "../ipc/stream";
  import { errorMessage } from "../errorMessage";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Segmented from "./Segmented.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";

  let mode = $state.raw<GameMode>({ enabled: false, volume: 100 });

  onMount(() => void getGameMode().then(({ enabled, volume }) => (mode = { enabled, volume })));

  async function change(next: GameMode) {
    const before = mode;
    mode = next;
    try {
      await setGameMode(next);
    } catch (err) {
      mode = before;
      spotifyStore.showToast(errorMessage(err));
    }
  }
</script>

<SettingRow
  title={t("Oyun modu")}
  badge={appState.inGame ? t("Şu an açık") : null}
  hint={t("Tam ekran bir oyun açıkken efektler ve animasyonlar durur, oyun kapanınca geri gelir.")}
>
  <Toggle checked={mode.enabled} label={t("Oyun modu")} onToggle={() => void change({ ...mode, enabled: !mode.enabled })} />
  {#snippet more()}
    {#if mode.enabled}
      <div class="spox-view-enter mt-3 flex flex-wrap items-center justify-between gap-3 text-[12px] text-[#b7bcc6]">
        <span>{t("Oyundayken müziğin sesi")}</span>
        <Segmented
          label={t("Oyundayken müziğin sesi")}
          value={mode.volume}
          options={[
            { value: 100, label: t("Aynı kalsın") },
            { value: 75, label: percent(75) },
            { value: 50, label: percent(50) },
            { value: 25, label: percent(25) },
          ]}
          onSelect={(volume) => void change({ ...mode, volume })}
        />
      </div>
    {/if}
  {/snippet}
</SettingRow>
