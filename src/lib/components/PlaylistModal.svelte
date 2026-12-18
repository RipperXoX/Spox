<script lang="ts">
  import { tick } from "svelte";

  interface Props {
    open: boolean;
    mode: "create" | "edit";
    initialName?: string;
    initialDescription?: string;
    onClose: () => void;
    onSubmit: (data: { name: string; description: string; isPublic: boolean }) => Promise<void>;
  }

  let {
    open,
    mode,
    initialName = "",
    initialDescription = "",
    onClose,
    onSubmit,
  }: Props = $props();

  let name = $state("");
  let description = $state("");
  let isPublic = $state(false);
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
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    errorText = null;
    try {
      await onSubmit({ name: name.trim(), description: description.trim(), isPublic });
      busy = false;
      onClose();
    } catch (err) {
      errorText = String(err);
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
      class="w-full max-w-md rounded-2xl bg-[#1d1f24] p-5 shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
    >
      <h2 class="text-base font-medium text-[#eceef2]">
        {mode === "create" ? "Yeni Çalma Listesi" : "Çalma Listesini Düzenle"}
      </h2>

      <div class="mt-4 space-y-3">
        <label class="block space-y-1">
          <span class="text-[11.5px] text-[#8e939f]">Liste Adı</span>
          <input
            bind:this={nameInputEl}
            type="text"
            bind:value={name}
            disabled={busy}
            placeholder="Örn: Gece Sürüşü"
            class="w-full rounded-xl bg-[#131418] px-3 py-2 text-[13px] text-[#eceef2] placeholder-[#5d626d] ring-1 ring-white/[0.08] outline-none focus:ring-white/20 disabled:opacity-50"
          />
        </label>

        <label class="block space-y-1">
          <span class="text-[11.5px] text-[#8e939f]">Açıklama</span>
          <textarea
            bind:value={description}
            disabled={busy}
            rows="3"
            placeholder="İsteğe bağlı açıklama..."
            class="w-full resize-none rounded-xl bg-[#131418] px-3 py-2 text-[13px] text-[#eceef2] placeholder-[#5d626d] ring-1 ring-white/[0.08] outline-none focus:ring-white/20 disabled:opacity-50"
          ></textarea>
        </label>

        {#if mode === "create"}
          <label class="flex items-center gap-2 text-xs text-[#989da8]">
            <input type="checkbox" bind:checked={isPublic} disabled={busy} class="accent-[#2ec26b]" />
            <span>Herkese açık çalma listesi</span>
          </label>
        {/if}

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
          class="rounded-xl bg-white/[0.05] px-3.5 py-1.5 text-xs text-[#b7bcc6] hover:bg-white/[0.09] disabled:opacity-45"
        >
          İptal
        </button>
        <button
          type="submit"
          disabled={busy || !name.trim()}
          class="rounded-xl bg-[#eceef2] px-4 py-1.5 text-xs font-medium text-[#111214] hover:bg-white disabled:opacity-45"
        >
          {busy ? "Kaydediliyor..." : mode === "create" ? "Oluştur" : "Kaydet"}
        </button>
      </div>
    </form>
  </div>
{/if}
