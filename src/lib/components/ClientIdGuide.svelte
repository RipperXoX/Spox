<script lang="ts">
  import { openExternalUrl } from "../ipc/commands";
  import Icon from "./Icon.svelte";

  interface Props {
    value: string;
    redirectUri: string;
    onChange: (nextValue: string) => void;
    actionLabel?: string;
    actionBusy?: boolean;
    onAction?: () => void | Promise<void>;
  }

  let {
    value,
    redirectUri,
    onChange,
    actionLabel,
    actionBusy = false,
    onAction,
  }: Props = $props();

  let copiedRedirect = $state(false);
  let pasteError = $state<string | null>(null);

  const DASHBOARD_CREATE_URL = "https://developer.spotify.com/dashboard/create";

  const trimmed = $derived(value.trim());
  const isValidFormat = $derived(/^[a-f0-9]{32}$/i.test(trimmed));

  function extractClientId(raw: string): string {
    const match = raw.match(/\b[a-f0-9]{32}\b/i);
    return match ? match[0].toLowerCase() : raw.trim();
  }

  async function openDashboard() {
    await openExternalUrl(DASHBOARD_CREATE_URL).catch(() => {});
  }

  async function copyRedirect() {
    try {
      await navigator.clipboard.writeText(redirectUri);
      copiedRedirect = true;
      setTimeout(() => (copiedRedirect = false), 1800);
    } catch {
      copiedRedirect = false;
    }
  }

  async function pasteFromClipboard() {
    pasteError = null;
    try {
      const text = await navigator.clipboard.readText();
      const extracted = extractClientId(text);
      if (!extracted) {
        pasteError = "Panoda metin bulunamadı.";
        return;
      }
      onChange(extracted);
      if (!/^[a-f0-9]{32}$/i.test(extracted)) {
        pasteError = "Panodaki metin 32 karakterlik Client ID formatında görünmüyor.";
      }
    } catch {
      pasteError = "Pano okunamadı; kutuya Ctrl+V ile yapıştırabilirsin.";
    }
  }
</script>

<div class="space-y-3 rounded-xl bg-[#151619] p-4 text-left ring-1 ring-white/[0.06]">
  <div class="text-[11.5px] leading-relaxed text-[#989da8]">
    Kendi ücretsiz Spotify geliştirici anahtarını 30 saniyede eklersen public API hız limitine (429) hiç takılmazsın; liste oluşturma, düzenleme ve beğenme anında çalışır.
  </div>

  <!-- Step 1 -->
  <div class="flex items-start gap-2.5">
    <span class="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-md bg-white/[0.07] text-[11px] font-medium text-[#eceef2]">
      1
    </span>
    <div class="min-w-0 flex-1 space-y-1.5">
      <div class="text-xs text-[#d8dce3]">Spotify Developer Panelinde yeni uygulama oluştur</div>
      <button
        type="button"
        onclick={openDashboard}
        class="inline-flex items-center gap-1.5 rounded-lg bg-white/[0.08] px-3 py-1.5 text-[11.5px] font-medium text-[#eceef2] transition-colors hover:bg-white/[0.13]"
      >
        <Icon name="link" size={12} />
        <span>Spotify Developer Panelini Aç</span>
      </button>
    </div>
  </div>

  <!-- Step 2 -->
  <div class="flex items-start gap-2.5">
    <span class="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-md bg-white/[0.07] text-[11px] font-medium text-[#eceef2]">
      2
    </span>
    <div class="min-w-0 flex-1 space-y-1.5">
      <div class="text-xs text-[#d8dce3]">
        App Name: <span class="font-medium text-[#eceef2]">Spox</span> yaz, aşağıdaki Redirect URI'yi ekle ve <span class="font-medium text-[#eceef2]">Web API</span> kutusunu işaretleyip <span class="font-medium text-[#eceef2]">Save</span>'e bas.
      </div>
      <div class="flex items-center gap-2 rounded-lg bg-[#111214] px-2.5 py-1.5 ring-1 ring-white/[0.06]">
        <code class="flex-1 truncate text-[11px] text-[#b4b9c4]">{redirectUri}</code>
        <button
          type="button"
          onclick={copyRedirect}
          class="inline-flex shrink-0 items-center gap-1 rounded-md bg-white/[0.05] px-2 py-1 text-[11px] text-[#d5d8e0] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name={copiedRedirect ? "check" : "copy"} size={12} />
          <span>{copiedRedirect ? "Kopyalandı" : "Kopyala"}</span>
        </button>
      </div>
    </div>
  </div>

  <!-- Step 3 -->
  <div class="flex items-start gap-2.5">
    <span class="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-md bg-white/[0.07] text-[11px] font-medium text-[#eceef2]">
      3
    </span>
    <div class="min-w-0 flex-1 space-y-1.5">
      <div class="text-xs text-[#d8dce3]">
        Açılan sayfada <span class="font-medium text-[#eceef2]">Settings</span> → <span class="font-medium text-[#eceef2]">Client ID</span> değerini kopyalayıp buraya yapıştır:
      </div>
      <div class="flex gap-1.5">
        <input
          type="text"
          value={value}
          oninput={(e) => {
            pasteError = null;
            onChange(extractClientId((e.currentTarget as HTMLInputElement).value));
          }}
          placeholder="32 karakterlik Client ID..."
          class="min-w-0 flex-1 rounded-lg bg-[#111214] px-2.5 py-1.5 font-mono text-[11.5px] text-[#eceef2] placeholder-[#555a64] ring-1 ring-white/[0.07] outline-none focus:ring-white/20"
        />
        <button
          type="button"
          onclick={pasteFromClipboard}
          class="shrink-0 rounded-lg bg-white/[0.06] px-2.5 py-1.5 text-[11.5px] text-[#c7cbd4] transition-colors hover:bg-white/[0.11] hover:text-white"
        >
          Yapıştır
        </button>
      </div>

      {#if trimmed}
        {#if isValidFormat}
          <div class="flex items-center gap-1 text-[11px] text-[#6ed494]">
            <Icon name="check" size={12} />
            <span>Geçerli Client ID algılandı</span>
          </div>
        {:else}
          <div class="text-[11px] text-amber-300/90">
            Spotify Client ID 32 karakterli harf/rakamdan (hex) oluşur.
          </div>
        {/if}
      {/if}

      {#if pasteError}
        <div class="text-[11px] text-amber-300/90">{pasteError}</div>
      {/if}

      {#if actionLabel && onAction}
        <div class="pt-1">
          <button
            type="button"
            disabled={actionBusy || (trimmed.length > 0 && !isValidFormat)}
            onclick={() => void onAction()}
            class="rounded-xl bg-[#eceef2] px-3.5 py-1.5 text-xs font-medium text-[#111214] transition-colors hover:bg-white disabled:opacity-45"
          >
            {actionLabel}
          </button>
        </div>
      {/if}
    </div>
  </div>
</div>
