<script lang="ts">
  import { locale, t } from "../i18n";
  import { BUTTON } from "../buttonStyles";
  import { alarmStore } from "../stores/alarm.svelte";
  import { appState } from "../stores/app.svelte";
  import SettingRow from "./SettingRow.svelte";

  const next = $derived(alarmStore.view.nextAt);
  const when = $derived(
    next && new Date(next).toLocaleString(locale, { weekday: "long", hour: "2-digit", minute: "2-digit" })
  );
</script>

<SettingRow
  title={t("Müzikle Uyan")}
  badge={when || null}
  hint={t("Seçtiğin saatte listen çalmaya başlar, istersen kısıktan yükselerek.")}
>
  <button type="button" class={BUTTON} onclick={() => (appState.alarmModal = true)}>
    {when ? t("Düzenle") : t("Alarm kur")}
  </button>
</SettingRow>
