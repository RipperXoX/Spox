<script lang="ts">
  import { t } from "../i18n";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { appState, type LayoutProfile } from "../stores/app.svelte";
  import {
    look,
    PANELS,
    PART_NAMES,
    PLACE_NAMES,
    PLACES_OF,
    PRESETS,
    type PartId,
    type ViewKind,
  } from "../stores/look.svelte";
  import LookSketch from "./LookSketch.svelte";
  import Segmented from "./Segmented.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";
  import ViewChoice from "./ViewChoice.svelte";

  const LAYOUTS: { value: LayoutProfile; label: string }[] = [
    { value: "classic", label: t("Klasik") },
    { value: "compact", label: t("Kompakt") },
    { value: "zen", label: "Zen" },
  ];

  const PAGES: { kind: ViewKind; title: string; hint?: string }[] = [
    { kind: "home", title: t("Ana Sayfa"), hint: t("Sade görünümde kapaklar ve mixler Sana Özel sayfasında durur.") },
    { kind: "head", title: t("Liste ve albüm başlığı") },
    { kind: "songs", title: t("Şarkı satırları") },
    { kind: "rows", title: t("Kapak sıraları") },
    { kind: "cards", title: t("Kapak kartları") },
    { kind: "covers", title: t("Kapak boyutu") },
  ];
  const WHOLE: { kind: ViewKind; title: string; hint?: string }[] = [
    { kind: "corners", title: t("Köşeler") },
    { kind: "surface", title: t("Paneller") },
    { kind: "motion", title: t("Hareketler"), hint: t("Eco modunda hareket yoktur.") },
  ];
</script>

{#snippet places(part: PartId)}
  <Segmented
    label={t("{0} yeri", PART_NAMES[part])}
    value={look.placeOf(part)}
    options={PLACES_OF[part].map((place) => ({ value: place, label: PLACE_NAMES[place] }))}
    onSelect={(place) => look.move(part, place)}
  />
{/snippet}

{#snippet choice(item: { kind: ViewKind; title: string; hint?: string })}
  <SettingRow title={item.title} hint={item.hint}>
    {#snippet more()}
      <div class="mt-3"><ViewChoice kind={item.kind} wide /></div>
    {/snippet}
  </SettingRow>
{/snippet}

{#snippet heading(text: string)}
  <h2 class="pt-8 pb-2 text-[16px] font-semibold tracking-tight text-ink">{text}</h2>
{/snippet}

<SettingRow
  title={t("Parçaları kendin yerleştir")}
  hint={t("Kenar çubuğunu, oynatıcıyı, sırayı ve arkadaşları tutup istediğin yere bırak.")}
>
  <button type="button" onclick={() => look.startArranging()} class={PRIMARY}>{t("Düzenle")}</button>
</SettingRow>

<SettingRow title={t("Hazır düzenler")} hint={t("Biriyle başla, sonra istediğin parçasını değiştir.")}>
  {#snippet more()}
    <div class="mt-3 grid grid-cols-[repeat(auto-fill,minmax(112px,1fr))] gap-3">
      {#each PRESETS as preset (preset.id)}
        {@const on = look.isPreset(preset)}
        <button type="button" aria-pressed={on} onclick={() => look.use(preset)} class="group min-w-0 text-start">
          <span
            class="flex aspect-[8/5] w-full overflow-hidden rounded-xl bg-white/[0.05] ring-inset transition-[background-color,box-shadow] group-hover:bg-white/[0.09] {on
              ? 'text-[var(--spox-accent)] ring-2 ring-accent'
              : 'text-mid ring-1 ring-white/[0.08]'}"
          >
            <LookSketch name="preset-{preset.id}" />
          </span>
          <span dir="auto" class="mt-1.5 block truncate text-[12px] {on ? 'font-medium text-ink' : 'text-mid'}">
            {preset.label}
          </span>
        </button>
      {/each}
    </div>
  {/snippet}
</SettingRow>

{@render heading(t("Parçalar"))}
<SettingRow title={PART_NAMES.sidebar} hint={t("Kompakt kenar çubuğunu daraltır, Zen gizler.")}>
  <Segmented
    label={t("Yerleşim")}
    value={appState.layout}
    options={LAYOUTS}
    onSelect={(layout) => appState.setLayout(layout)}
  />
  {@render places("sidebar")}
</SettingRow>
<SettingRow
  title={PART_NAMES.player}
  hint={t("Solda ya da sağda dikey bir cam adaya dönüşür ve şarkı ilerledikçe su gibi dolar.")}
>
  {@render places("player")}
  {#snippet more()}
    {#if look.hasViews("player")}<div class="mt-3"><ViewChoice kind="player" wide /></div>{/if}
  {/snippet}
</SettingRow>
{#if look.playerAtSide}
  <SettingRow title={t("Su sallansın")} hint={t("Oynatıcıyı ya da pencereyi taşıyınca su çalkalanır, sonra durulur.")}>
    <Toggle checked={look.waterSways} label={t("Su sallansın")} onToggle={() => look.setWaterSways(!look.waterSways)} />
  </SettingRow>
{/if}
<SettingRow title={PART_NAMES.side} hint={t("Kendi yeri olmayan parçalar burada sekmelerle açılır.")}>
  {@render places("side")}
</SettingRow>
{#each PANELS as id (id)}
  <SettingRow title={PART_NAMES[id]}>
    {@render places(id)}
    {#snippet more()}
      {#if look.hasViews(id)}<div class="mt-3"><ViewChoice kind={id} wide /></div>{/if}
    {/snippet}
  </SettingRow>
{/each}

{@render heading(t("Sayfalar"))}
{#each PAGES as item (item.kind)}{@render choice(item)}{/each}

{@render heading(t("Bütün uygulama"))}
{#each WHOLE as item (item.kind)}{@render choice(item)}{/each}
<SettingRow title={t("Açılış animasyonu")} hint={t("Spox açılırken kısa bir selam verir, müziği bekletmez.")}>
  <Toggle checked={look.intro} label={t("Açılış animasyonu")} onToggle={() => look.setIntro(!look.intro)} />
</SettingRow>

<SettingRow title={t("Her şeyi ilk haline getir")}>
  <button type="button" onclick={() => look.use(PRESETS[0])} class={BUTTON}>{t("Sıfırla")}</button>
</SettingRow>
