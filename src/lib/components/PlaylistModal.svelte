<script lang="ts">
  import { t } from "../i18n";
  import { tick } from "svelte";
  import { pastedImage, toCoverImage } from "../coverImage";
  import { errorMessage } from "../errorMessage";

  interface Props {
    open: boolean;
    mode: "create" | "edit";
    initialName?: string;
    initialDescription?: string;
    initialCoverUrl?: string | null;
    /** False for the cover Spotify makes from the songs. */
    coverRemovable?: boolean;
    onClose: () => void;
    onSubmit: (data: {
      name: string;
      description: string;
      isPublic?: boolean;
      /** A new picture, null to remove the current one, undefined to keep it. */
      cover?: string | null;
    }) => Promise<void>;
  }

  let {
    open,
    mode,
    initialName = "",
    initialDescription = "",
    initialCoverUrl = null,
    coverRemovable = false,
    onClose,
    onSubmit,
  }: Props = $props();

  let name = $state("");
  let description = $state("");
  let isPublic = $state(false);
  let visibilityTouched = $state(false);
  let cover = $state<string | null | undefined>(undefined);
  const coverPreview = $derived(cover === undefined ? initialCoverUrl : cover);
  let fileInputEl = $state<HTMLInputElement | null>(null);
  let busy = $state(false);
  let errorText = $state<string | null>(null);
  let nameInputEl = $state<HTMLInputElement | null>(null);

  function safeClose() {
    if (busy) return;
    onClose();
  }

  $effect(() => {
    if (!open) return;
    name = initialName;
    description = initialDescription;
    isPublic = false;
    visibilityTouched = false;
    cover = undefined;
    errorText = null;
    void tick().then(() => {
      nameInputEl?.focus();
      nameInputEl?.select();
    });
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        safeClose();
      }
    };
    const onPaste = (e: ClipboardEvent) => {
      const image = pastedImage(e);
      if (!image) return;
      e.preventDefault();
      void useImage(image);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("paste", onPaste);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("paste", onPaste);
    };
  });

  async function useImage(file: File) {
    if (busy) return;
    try {
      cover = await toCoverImage(file);
      errorText = null;
    } catch (err) {
      errorText = errorMessage(err);
    }
  }

  function handleFileSelected(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file) void useImage(file);
  }

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    errorText = null;
    try {
      await onSubmit({
        name: name.trim(),
        description: description.trim(),
        isPublic: mode === "create" || visibilityTouched ? isPublic : undefined,
        cover,
      });
      busy = false;
      onClose();
    } catch (err) {
      errorText = errorMessage(err);
      busy = false;
    }
  }
</script>

{#if open}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 backdrop-blur-[2px]"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    onclick={(e) => {
      if (e.target === e.currentTarget) safeClose();
    }}
    onkeydown={(e) => e.key === "Escape" && safeClose()}
  >
    <form
      onsubmit={handleSubmit}
      class="spox-pop-enter w-full max-w-md rounded-2xl bg-raised p-5 shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
    >
      <h2 class="text-base font-medium text-ink">
        {mode === "create" ? t("Yeni Çalma Listesi") : t("Çalma Listesini Düzenle")}
      </h2>

      <div class="mt-4 space-y-3">
        <!-- Cover Image Picker -->
        <div class="flex items-center gap-3.5 rounded-xl bg-panel p-2.5 ring-1 ring-white/[0.06]">
          <button
            type="button"
            disabled={busy}
            onclick={() => fileInputEl?.click()}
            class="group relative flex h-16 w-16 shrink-0 items-center justify-center overflow-hidden rounded-xl bg-white/[0.05] text-muted ring-1 ring-white/[0.08] transition-colors hover:ring-accent/50"
            title={t("Kapak fotoğrafı seç")}
          >
            {#if coverPreview}
              <img src={coverPreview} alt={t("Kapak önizleme")} class="h-full w-full object-cover" />
            {:else}
              <span class="text-[11px] font-medium">{t("Kapak")}</span>
            {/if}
          </button>
          <div class="min-w-0 flex-1">
            <div class="text-xs font-medium text-ink">{t("Kapak Fotoğrafı")}</div>
            <div class="mt-0.5 text-[11px] text-muted">
              {t("Bir görsel seç veya Ctrl+V ile yapıştır; Spox ortasını kare olarak kırpar.")}
            </div>
            <div class="mt-2 flex items-center gap-1.5">
              <button
                type="button"
                disabled={busy}
                onclick={() => fileInputEl?.click()}
                class="rounded-lg bg-white/[0.08] px-2.5 py-1 text-[11px] font-medium text-ink transition-colors hover:bg-white/[0.14] disabled:opacity-50"
              >
                {t("Dosya Aç")}
              </button>
              {#if cover !== undefined}
                <button
                  type="button"
                  disabled={busy}
                  onclick={() => (cover = undefined)}
                  class="rounded-lg px-2 py-1 text-[11px] text-mid hover:text-white"
                >
                  {t("Geri Al")}
                </button>
              {:else if coverRemovable && initialCoverUrl}
                <button
                  type="button"
                  disabled={busy}
                  onclick={() => (cover = null)}
                  class="rounded-lg px-2 py-1 text-[11px] text-mid hover:text-white"
                >
                  {t("Kapağı Kaldır")}
                </button>
              {/if}
            </div>
          </div>
          <input
            bind:this={fileInputEl}
            type="file"
            accept="image/*"
            onchange={handleFileSelected}
            class="hidden"
          />
        </div>

        <label class="block space-y-1">
          <span class="text-[11.5px] text-mid">{t("Liste Adı")}</span>
          <input
            bind:this={nameInputEl}
            type="text"
            bind:value={name}
            disabled={busy}
            placeholder={t("Örn: Gece Sürüşü")}
            class="w-full rounded-xl bg-panel px-3 py-2 text-[13px] text-ink placeholder-faint ring-1 ring-white/[0.08] outline-none focus:ring-white/20 disabled:opacity-50"
          />
        </label>

        <label class="block space-y-1">
          <span class="text-[11.5px] text-mid">{t("Açıklama")}</span>
          <textarea
            bind:value={description}
            disabled={busy}
            rows="3"
            placeholder={t("İsteğe bağlı açıklama...")}
            class="w-full resize-none rounded-xl bg-panel px-3 py-2 text-[13px] text-ink placeholder-faint ring-1 ring-white/[0.08] outline-none focus:ring-white/20 disabled:opacity-50"
          ></textarea>
        </label>

        <div class="flex items-center justify-between gap-3 rounded-xl bg-panel px-3 py-2.5 ring-1 ring-white/[0.06]">
          <div>
            <div class="text-xs font-medium text-ink">{t("Görünürlük")}</div>
            <div class="text-[11px] text-muted">
              {mode === "edit" && !visibilityTouched
                ? t("Değiştirilmezse mevcut gizlilik korunur.")
                : isPublic
                  ? t("Profilinde ve bağlantıyla herkes görebilir.")
                  : t("Yalnızca sen görebilirsin (Gizli).")}
            </div>
          </div>
          <div class="flex shrink-0 gap-1 rounded-lg bg-raised p-0.5">
            <button
              type="button"
              disabled={busy}
              onclick={() => {
                isPublic = false;
                visibilityTouched = true;
              }}
              class="rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors {(mode === 'create' || visibilityTouched) && !isPublic
                ? 'bg-accent/18 text-accent-soft ring-1 ring-accent/45'
                : 'text-muted hover:text-soft'}"
            >
              {t("Gizli")}
            </button>
            <button
              type="button"
              disabled={busy}
              onclick={() => {
                isPublic = true;
                visibilityTouched = true;
              }}
              class="rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors {(mode === 'create' || visibilityTouched) && isPublic
                ? 'bg-accent/18 text-accent-soft ring-1 ring-accent/45'
                : 'text-muted hover:text-soft'}"
            >
              {t("Herkese Açık")}
            </button>
          </div>
        </div>

        {#if errorText}
          <div class="rounded-xl bg-red-500/10 px-3 py-2 text-xs text-red-300 ring-1 ring-red-400/20">
            {errorText}
          </div>
        {/if}
      </div>

      <div class="mt-5 flex justify-end gap-2">
        <button
          type="button"
          disabled={busy}
          onclick={safeClose}
          class="rounded-xl bg-white/[0.05] px-3.5 py-1.5 text-xs text-dim hover:bg-white/[0.09] disabled:opacity-45"
        >
          {t("İptal")}
        </button>
        <button
          type="submit"
          disabled={busy || !name.trim()}
          class="rounded-xl bg-ink px-4 py-1.5 text-xs font-medium text-inverse hover:bg-white disabled:opacity-45"
        >
          {busy ? t("Kaydediliyor...") : mode === "create" ? t("Oluştur") : t("Kaydet")}
        </button>
      </div>
    </form>
  </div>
{/if}
