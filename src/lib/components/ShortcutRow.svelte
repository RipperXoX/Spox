<script lang="ts">
  import { t } from "../i18n";
  import { comboOf, comboProblem, globalComboOf } from "../shortcuts";
  import Icon from "./Icon.svelte";
  import KeyCaps from "./KeyCaps.svelte";

  interface Props {
    label: string;
    combo: string;
    /** Works in every program, not only in Spox. */
    everywhere?: boolean;
    /** Another program holds these keys, so they do nothing here. */
    taken?: boolean;
    disabled?: boolean;
    changed?: boolean;
    /** Returns the name of what uses this combo already. Without one it is saved right away. */
    usedBy: (combo: string) => string | null;
    /** An empty combo takes the shortcut away. */
    onSave: (combo: string) => void;
    onReset: () => void;
  }

  let {
    label,
    combo,
    everywhere = false,
    taken = false,
    disabled = false,
    changed = false,
    usedBy,
    onSave,
    onReset,
  }: Props = $props();

  let listening = $state(false);
  let problem = $state<string | null>(null);
  let conflict = $state.raw<{ combo: string; label: string } | null>(null);

  function start() {
    problem = null;
    conflict = null;
    listening = true;
  }

  // Before everything else on the page, so that the keys do not also do what they do now.
  $effect(() => {
    if (!listening) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key === "Escape") {
        listening = false;
        return;
      }
      const pressed = everywhere ? globalComboOf(e) : comboOf(e);
      if (!pressed || e.repeat) return;
      problem = comboProblem(pressed, everywhere);
      if (problem) return;
      listening = false;
      if (pressed === combo) return;
      const other = usedBy(pressed);
      if (other) conflict = { combo: pressed, label: other };
      else onSave(pressed);
    };
    const stop = () => (listening = false);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("blur", stop);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("blur", stop);
    };
  });

  const SMALL =
    "flex h-7 w-7 items-center justify-center rounded-lg text-[#878c98] transition-colors hover:bg-white/[0.08] hover:text-white disabled:pointer-events-none disabled:opacity-0";
</script>

<div class="rounded-xl px-3 py-1.5 {listening || conflict ? 'bg-white/[0.05]' : 'hover:bg-white/[0.03]'}">
  <div class="flex min-h-8 items-center gap-2">
    <span class="min-w-0 flex-1 truncate text-[13px] text-[#d5d8e0]">{label}</span>
    <button type="button" class={SMALL} disabled={!changed || disabled} onclick={onReset} title={t("İlk haline döndür")} aria-label={t("{0}: ilk haline döndür", label)}>
      <Icon name="refresh" size={13} />
    </button>
    <button
      type="button"
      class={SMALL}
      disabled={!combo || disabled}
      onclick={() => {
        conflict = null;
        onSave("");
      }}
      title={t("Kısayolu kaldır")}
      aria-label={t("{0}: kısayolu kaldır", label)}
    >
      <Icon name="close" size={12} />
    </button>
    <button
      type="button"
      {disabled}
      onclick={() => (listening ? (listening = false) : start())}
      aria-label={t("{0}: kısayolu değiştir", label)}
      class="flex h-8 min-w-36 items-center justify-center rounded-lg px-2 text-[12px] ring-1 transition-colors disabled:opacity-50 {listening
        ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-[#38d9e8]/55'
        : taken
          ? 'bg-amber-500/10 text-amber-300 ring-amber-500/20 hover:bg-white/[0.08]'
          : 'bg-white/[0.03] text-[#787d89] ring-white/[0.07] hover:bg-white/[0.08]'}"
    >
      {#if listening}
        {t("Tuşlara bas…")}
      {:else if combo}
        <KeyCaps {combo} />
      {:else}
        {t("Tuş ata")}
      {/if}
    </button>
  </div>
  {#if listening}
    <p class="pb-1 text-right text-[11.5px] {problem ? 'text-amber-300' : 'text-[#787d89]'}">
      {problem ?? t("Vazgeçmek için Esc")}
    </p>
  {:else if conflict}
    <div class="flex flex-wrap items-center justify-end gap-2 pt-1 pb-1 text-[12px] text-[#b7bcc6]">
      <span class="flex flex-wrap items-center gap-1.5">
        <KeyCaps combo={conflict.combo} /> {t("şu an “{0}” için kullanılıyor.", conflict.label)}
      </span>
      <button
        type="button"
        onclick={() => {
          if (conflict) onSave(conflict.combo);
          conflict = null;
        }}
        class="rounded-lg bg-[#38d9e8]/18 px-2.5 py-1 font-medium text-[#5eead4]"
      >
        {t("Buraya al")}
      </button>
      <button
        type="button"
        onclick={() => (conflict = null)}
        class="rounded-lg bg-white/[0.08] px-2.5 py-1 text-[#d8dce3] hover:bg-white/[0.1]"
      >
        {t("Vazgeç")}
      </button>
    </div>
  {:else if taken}
    <p class="pb-1 text-right text-[11.5px] text-amber-300">
      {t("Bu tuşları başka bir program kullanıyor. Çalışması için başka tuş ata.")}
    </p>
  {/if}
</div>
