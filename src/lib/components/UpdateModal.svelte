<script lang="ts">
  import { onward, percent, t } from "../i18n";
  import { fileSize } from "../format";
  import { notesInLanguage, readReleaseNotes } from "../releaseNotes";
  import { onMount } from "svelte";
  import {
    listenUpdateProgress,
    type UpdateInfo,
    type UpdateProgressPayload,
  } from "../ipc/commands";

  interface Props {
    open: boolean;
    update: UpdateInfo | null;
    installing: boolean;
    errorText?: string | null;
    onInstall: () => void;
    onClose: () => void;
  }

  let { open, update, installing, errorText = null, onInstall, onClose }: Props = $props();

  const notes = $derived(update?.notes ? notesInLanguage(update.notes) : "");
  const changes = $derived.by(() => {
    const { news, fixes } = readReleaseNotes(notes);
    return [...news, ...fixes];
  });

  let progress = $state<UpdateProgressPayload>({
    downloaded: 0,
    total: null,
    stage: "downloading",
  });

  const pct = $derived.by(() => {
    if (!installing) return 0;
    if (progress.stage === "installing") return 100;
    if (progress.total && progress.total > 0) {
      return Math.min(99, Math.max(2, Math.round((progress.downloaded / progress.total) * 100)));
    }
    return 18;
  });

  onMount(() => {
    let unlisten: (() => void) | null = null;
    void listenUpdateProgress((p) => {
      progress = p;
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  });
</script>

{#if open && update}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-sm"
    role="dialog"
    aria-modal="true"
  >
    <div
      class="spox-pop-enter relative w-full max-w-md overflow-hidden rounded-3xl bg-panel p-6 shadow-[0_28px_80px_rgba(0,0,0,0.7)] ring-1 ring-white/[0.09]"
    >
      <!-- Subtle branded top glow -->
      <div
        class="pointer-events-none absolute -top-24 left-1/2 h-44 w-72 -translate-x-1/2 rounded-full blur-3xl"
        style="background: radial-gradient(circle, rgba(var(--spox-accent-rgb, 56, 217, 232), 0.24), transparent 70%);"
      ></div>

      <div class="relative flex flex-col items-center text-center">
        <div
          class="mb-4 flex h-14 w-14 items-center justify-center rounded-2xl bg-page shadow-lg ring-1 ring-accent/30"
        >
          <span class="text-xl font-bold tracking-tight text-accent-soft">SX</span>
        </div>

        <div
          class="mb-2 inline-flex items-center gap-2 rounded-full bg-accent/12 px-3 py-1 text-[11px] font-medium text-accent-soft ring-1 ring-accent/30"
        >
          <span>v{update.currentVersion}</span>
          <span class="opacity-50">→</span>
          <span>v{update.version}</span>
        </div>

        <h2 class="text-lg font-semibold tracking-tight text-ink">
          {installing
            ? progress.stage === "installing"
              ? t("Spox Güncelleniyor...")
              : t("Güncelleme İndiriliyor...")
            : t("Yeni Spox Sürümü Hazır")}
        </h2>

        <p class="mt-1 text-xs text-mid">
          {installing
            ? progress.stage === "installing"
              ? t("Paket doğrulanıyor ve uygulama yeniden başlatılıyor.")
              : t("Lütfen bekleyin, indirme tamamlandığında Spox otomatik güncellenecek.")
            : t("Performans, kararlılık ve yeni özellikler için güncellemeniz önerilir.")}
        </p>

        {#if notes && !installing}
          <div
            class="mt-4 max-h-36 w-full overflow-y-auto rounded-2xl bg-page/90 p-3.5 text-start text-[11.5px] leading-relaxed text-dim ring-1 ring-white/[0.06]"
          >
            {#if changes.length > 0}
              <ul class="space-y-2">
                {#each changes as item, i (i)}
                  <li dir="auto">
                    {#if item.title}<span class="font-semibold text-soft">{item.title}:</span>{/if}
                    {item.text}
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="whitespace-pre-line" dir="auto">{notes}</p>
            {/if}
          </div>
        {/if}

        {#if installing}
          <div class="mt-5 w-full space-y-2">
            <div class="flex items-center justify-between text-[11px] tabular-nums text-mid">
              <span>
                {progress.stage === "installing"
                  ? t("Kurulum hazırlanıyor")
                  : progress.total
                    ? `${fileSize(progress.downloaded)} / ${fileSize(progress.total)}`
                    : t("İndiriliyor...")}
              </span>
              <span class="font-semibold text-accent-soft">{percent(pct)}</span>
            </div>
            <div class="h-2 w-full overflow-hidden rounded-full bg-white/[0.08]">
              <div
                class="h-full rounded-full transition-all duration-300 ease-out"
                style="width: {pct}%; background: linear-gradient({onward > 0 ? 90 : 270}deg, var(--spox-accent, #38d9e8), var(--spox-accent-soft, #5eead4));"
              ></div>
            </div>
          </div>
        {/if}

        {#if errorText}
          <div class="mt-4 w-full rounded-xl bg-red-500/10 px-3 py-2 text-xs text-red-300 ring-1 ring-red-400/20">
            {errorText}
          </div>
        {/if}

        {#if !installing}
          <div class="mt-6 flex w-full gap-2.5">
            <button
              type="button"
              onclick={onClose}
              class="flex-1 rounded-xl bg-white/[0.06] py-2.5 text-xs font-medium text-dim transition-colors hover:bg-white/[0.1] hover:text-white"
            >
              {t("Sonra")}
            </button>
            <button
              type="button"
              onclick={onInstall}
              class="flex-1 rounded-xl bg-accent py-2.5 text-xs font-semibold text-inverse shadow-[0_6px_20px_rgba(56,217,232,0.25)] transition-all hover:brightness-110 active:scale-[0.98]"
            >
              {t("Şimdi Güncelle")}
            </button>
          </div>
        {/if}
      </div>
    </div>
  </div>
{/if}
