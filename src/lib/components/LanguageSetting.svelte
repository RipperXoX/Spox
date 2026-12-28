<script lang="ts">
  import { language, LANGUAGES, setLanguage, t } from "../i18n";
  import Segmented from "./Segmented.svelte";
  import SettingRow from "./SettingRow.svelte";
</script>

<SettingRow title={t("Dil")} hint={t("Değiştirince Spox'un sayfası yeniden açılır, müzik durmaz.")}>
  <Segmented label={t("Dil")} value={language} options={LANGUAGES} onSelect={setLanguage} />
</SettingRow>
