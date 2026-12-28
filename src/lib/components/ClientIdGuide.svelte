<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import { openExternalUrl, readCopiedClientId } from "../ipc/commands";
  import Icon from "./Icon.svelte";

  interface Props {
    redirectUri: string;
    connectedId?: string | null;
    busy?: boolean;
    onConnect: (clientId: string) => void | Promise<void>;
    onRemove: () => void | Promise<void>;
  }

  let { redirectUri, connectedId = null, busy = false, onConnect, onRemove }: Props = $props();

  const CREATE_URL = "https://developer.spotify.com/dashboard/create";
  const CLIENT_ID = /\b[a-f0-9]{32}\b/i;

  const formFields = $derived([
    { label: "App name", value: "Spox" },
    { label: "App description", value: t("Kişisel kullanım") },
    { label: "Redirect URIs", value: redirectUri },
  ]);

  let input = $state("");
  let pageOpened = $state(false);
  let copiedField = $state<string | null>(null);

  const clientId = $derived(input.match(CLIENT_ID)?.[0].toLowerCase() ?? null);
  const step = $derived(clientId ? 3 : pageOpened ? 2 : 1);

  async function openSpotify() {
    pageOpened = true;
    await openExternalUrl(CREATE_URL).catch(() => {});
  }

  async function copyField(field: { label: string; value: string }) {
    await navigator.clipboard.writeText(field.value).catch(() => {});
    copiedField = field.label;
  }

  // The user copies the ID in the browser and comes back: nothing left to paste.
  onMount(() => {
    const onFocus = async () => {
      if (clientId || busy) return;
      const copied = await readCopiedClientId();
      if (copied && copied !== connectedId && !clientId) input = copied;
    };
    window.addEventListener("focus", onFocus);
    void onFocus();
    return () => window.removeEventListener("focus", onFocus);
  });
</script>

{#snippet heading(number: number, title: string)}
  <div class="flex items-center gap-2.5">
    <span
      class="flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-[11px] font-semibold {step > number
        ? 'bg-[#38d9e8]/18 text-[#5eead4]'
        : step === number
          ? 'bg-[#38d9e8] text-[#111214]'
          : 'bg-white/[0.07] text-[#8b909c]'}"
    >
      {#if step > number}<Icon name="check" size={11} />{:else}{number}{/if}
    </span>
    <span class="text-[12.5px] font-medium {step >= number ? 'text-[#eceef2]' : 'text-[#8b909c]'}">{title}</span>
  </div>
{/snippet}

<div class="space-y-4 rounded-xl bg-[#111214] p-4 text-left text-[11.5px] leading-relaxed text-[#989da8] ring-1 ring-white/[0.06]">
  <p>
    {t("Resmi DRM motoru, sana ait ücretsiz bir Spotify kimliğiyle çalışır. Bunu bir kez yapman yeterli. Spotify Premium gerekir.")}
  </p>

  <section class="space-y-2.5">
    {@render heading(1, t("Spotify'da uygulama oluştur"))}
    <div class="space-y-2.5 pl-[30px]">
      <p>{t("Açılan sayfada giriş yap ve formu şu bilgilerle doldur:")}</p>
      <dl class="divide-y divide-white/[0.05] rounded-lg bg-white/[0.03] ring-1 ring-white/[0.06]">
        {#each formFields as field (field.label)}
          <div class="flex items-center gap-3 py-1 pr-1.5 pl-3">
            <dt class="w-28 shrink-0 text-[#8b909c]">{field.label}</dt>
            <dd class="min-w-0 flex-1 truncate font-mono text-[11px] text-[#d5d8e0]">{field.value}</dd>
            <button
              type="button"
              onclick={() => void copyField(field)}
              aria-label={t("{0} değerini kopyala", field.label)}
              class="inline-flex shrink-0 items-center gap-1 rounded-md px-2 py-1 text-[11px] text-[#b7bcc6] transition-colors hover:bg-white/[0.08] hover:text-white"
            >
              <Icon name={copiedField === field.label ? "check" : "copy"} size={12} />
              {copiedField === field.label ? t("Kopyalandı") : t("Kopyala")}
            </button>
          </div>
        {/each}
      </dl>
      <p>
        {t("Hangi API'yi kullanacağın sorulursa")} <strong class="font-medium text-[#d5d8e0]">Web API</strong> {t("ve")}
        <strong class="font-medium text-[#d5d8e0]">Web Playback SDK</strong>{t("'yı işaretle. Şartları onaylayıp")}
        <strong class="font-medium text-[#d5d8e0]">Save</strong>{t("'e bas.")}
      </p>
      <button
        type="button"
        onclick={() => void openSpotify()}
        class="inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[11.5px] font-semibold transition-colors {step === 1
          ? 'bg-[#38d9e8] text-[#111214] hover:bg-[#5eead4]'
          : 'bg-white/[0.07] text-[#d5d8e0] hover:bg-white/[0.12]'}"
      >
        <Icon name="link" size={12} />
        {t("Spotify sayfasını aç")}
      </button>
    </div>
  </section>

  <section class="space-y-2.5">
    {@render heading(2, t("Client ID'yi kopyala ve Spox'a dön"))}
    <div class="space-y-2 pl-[30px]">
      <p>
        {t("Kaydedince açılan sayfada")} <strong class="font-medium text-[#d5d8e0]">Client ID</strong> {t("yazar. Kopyalayıp Spox'a dön, buraya kendiliğinden gelir. Client secret gerekmez, onu kimseyle paylaşma.")}
      </p>
      <input
        type="text"
        bind:value={input}
        aria-label="Client ID"
        placeholder={t("32 karakterlik Client ID")}
        spellcheck="false"
        class="w-full rounded-lg bg-[#181a1e] px-2.5 py-1.5 font-mono text-[11.5px] text-[#eceef2] ring-1 ring-white/[0.08] placeholder:text-[#5c616d] focus:ring-[#38d9e8]/50 focus:outline-none"
      />
      <div role="status">
        {#if clientId}
          <span class="text-[#5eead4]">{t("Client ID bulundu.")}</span>
        {:else if input.trim()}
          <span class="text-amber-300/90">{t("Bu bir Client ID değil. 32 harf ve rakamdan oluşur.")}</span>
        {/if}
      </div>
    </div>
  </section>

  <section class="space-y-2.5">
    {@render heading(3, t("Hesabını bağla"))}
    <div class="space-y-2 pl-[30px]">
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={busy || !clientId}
          onclick={() => clientId && void onConnect(clientId)}
          class="rounded-lg bg-[#38d9e8] px-3 py-1.5 text-[11.5px] font-semibold text-[#111214] transition-colors hover:bg-[#5eead4] disabled:opacity-40"
        >
          {busy ? t("Tarayıcıda onayını bekliyor...") : t("Spotify'a bağlan")}
        </button>
        {#if connectedId}
          <button
            type="button"
            disabled={busy}
            onclick={() => void onRemove()}
            class="rounded-lg bg-white/[0.07] px-2.5 py-1.5 text-[11.5px] font-medium text-[#d5d8e0] transition-colors hover:bg-white/[0.12] disabled:opacity-50"
          >
            {t("Bağlı kimliği kaldır")}
          </button>
        {/if}
      </div>
      {#if busy}
        <p>
          {t("Tarayıcıda \"Invalid redirect URI\" yazarsa, 1. adımdaki Redirect URIs değerini uygulamanın Settings sayfasına ekle.")}
        </p>
      {/if}
    </div>
  </section>
</div>
