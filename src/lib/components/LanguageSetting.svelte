<script lang="ts">
  import { languageChoice, setLanguage, systemLanguage, t, type LanguageChoice } from "../i18n";
  import { LANGUAGES } from "../i18n/languages";
  import SettingRow from "./SettingRow.svelte";
</script>

<SettingRow title={t("Dil")} hint={t("Değiştirince Spox'un sayfası yeniden açılır, müzik durmaz.")}>
  <select
    aria-label={t("Dil")}
    value={languageChoice}
    onchange={(e) => setLanguage(e.currentTarget.value as LanguageChoice)}
    class="max-w-64 rounded-xl bg-panel px-3 py-2 text-[12.5px] text-ink outline-none ring-1 ring-white/[0.06] focus:ring-accent/45"
  >
    <option value="auto">{t("Bilgisayarın dili ({0})", LANGUAGES[systemLanguage].label)}</option>
    {#each Object.entries(LANGUAGES) as [code, { label }] (code)}
      <option value={code} lang={code}>{label}</option>
    {/each}
  </select>
</SettingRow>
