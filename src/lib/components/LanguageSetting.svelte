<script lang="ts">
  import { languageChoice, setLanguage, systemLanguage, t, type LanguageChoice } from "../i18n";
  import { LANGUAGES } from "../i18n/languages";
  import Select from "./Select.svelte";
  import SettingRow from "./SettingRow.svelte";
</script>

<SettingRow title={t("Dil")} hint={t("Değiştirince Spox'un sayfası yeniden açılır, müzik durmaz.")}>
  <Select
    label={t("Dil")}
    value={languageChoice}
    options={[
      { value: "auto", label: t("Bilgisayarın dili ({0})", LANGUAGES[systemLanguage].label) },
      ...Object.entries(LANGUAGES).map(([code, { label }]) => ({ value: code as LanguageChoice, label, lang: code })),
    ]}
    onSelect={setLanguage}
  />
</SettingRow>
