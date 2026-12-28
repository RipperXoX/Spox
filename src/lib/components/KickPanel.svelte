<script lang="ts">
  import { fromEngine, t } from "../i18n";
  import { onMount } from "svelte";
  import { openExternalUrl } from "../ipc/commands";
  import { cancelKick, connectKick, disconnectKick, getKick, setKick, type KickSettings, type KickView } from "../ipc/kick";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";

  const RETURN_TO = "http://localhost:8899/login";
  /** As they are called on Kick's page. */
  const SCOPES = [
    t("Kullanıcı bilgilerini okuyun"),
    t("Bir kanaldaki kanal puanı ödülleri bilgilerini oku"),
    t("Bir kanaldaki kanal puanı ödüllerini oku, ekle, düzenle ve sil"),
  ];
  const FIELD =
    "w-full rounded-xl bg-[#131418] px-3 py-2 text-[12px] text-[#eceef2] placeholder-[#656a75] ring-1 ring-white/[0.06] outline-none focus:ring-white/[0.16]";

  let view = $state.raw<KickView | null>(null);
  let open = $state(false);
  let clientId = $state("");
  let clientSecret = $state("");
  let cost = $state(500);
  let connecting = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const settings = $derived(view?.settings);

  function show(next: KickView) {
    // What is being typed stays.
    if (next.settings.cost !== view?.settings.cost) cost = next.settings.cost;
    view = next;
  }

  onMount(() => {
    const look = () => void getKick().then(show);
    look();
    const timer = setInterval(look, 15_000);
    return () => clearInterval(timer);
  });

  async function connect() {
    connecting = true;
    error = null;
    try {
      show(await connectKick(clientId, clientSecret));
      clientId = clientSecret = "";
      open = false;
      spotifyStore.showToast(t("Kick hesabı bağlandı: {0}", view?.name));
    } catch (err) {
      if (connecting) error = errorMessage(err);
    } finally {
      connecting = false;
    }
  }

  function stop() {
    connecting = false;
    open = false;
    error = null;
    void cancelKick();
  }

  async function change(run: () => Promise<KickView>) {
    busy = true;
    error = null;
    try {
      show(await run());
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  function save(news: Partial<KickSettings>) {
    if (settings) void change(() => setKick({ ...settings, cost: Math.max(1, Math.round(cost || 1)), ...news }));
  }

  async function copyAddress() {
    try {
      await navigator.clipboard.writeText(RETURN_TO);
      spotifyStore.showToast(t("Kopyalandı"));
    } catch {
      spotifyStore.showToast(t("Bağlantı kopyalanamadı"));
    }
  }
</script>

<SettingRow
  title={t("Kick şarkı isteği")}
  badge={view?.name}
  hint={view?.name
    ? t("İzleyicin \"Şarkı isteği\" ödülünü sadakat puanıyla alır, şarkı çalma sırasının üstüne düşer. Reddettiğin istek Kick'te de reddedilir.")
    : t("İzleyicilerin sadakat puanıyla şarkı istesin. Kick hesabını bir kez bağlaman gerekir.")}
  error={error ?? fromEngine(view?.error ?? "")}
>
  {#if view?.name}
    <Toggle
      checked={settings?.enabled ?? false}
      label={t("Kick şarkı isteği")}
      disabled={busy}
      onToggle={() => save({ enabled: !settings?.enabled })}
    />
  {:else}
    <button type="button" aria-expanded={open} onclick={() => (open ? stop() : (open = true))} class={BUTTON}>
      {open ? t("Vazgeç") : t("Bağla")}
    </button>
  {/if}
  {#snippet more()}
    {#if view?.name}
      <div class="mt-3 flex flex-wrap items-end gap-x-5 gap-y-3 text-[11.5px] text-[#8e939f]">
        <form
          class="flex items-end gap-2"
          onsubmit={(e) => {
            e.preventDefault();
            save({});
          }}
        >
          <label class="w-32">
            <span class="mb-1 block">{t("Bir şarkı kaç puan?")}</span>
            <input type="number" min="1" max="10000000" bind:value={cost} disabled={busy} class={FIELD} />
          </label>
          {#if cost !== settings?.cost}
            <button type="submit" disabled={busy} class={BUTTON}>{t("Kaydet")}</button>
          {/if}
        </form>
        <div class="flex items-center gap-2.5 pb-1.5">
          <Toggle
            checked={settings?.auto ?? false}
            label={t("Onaylamadan sıraya al")}
            disabled={busy}
            onToggle={() => save({ auto: !settings?.auto })}
          />
          <span>{t("Onaylamadan sıraya al")}</span>
        </div>
        <button type="button" disabled={busy} onclick={() => void change(disconnectKick)} class="{BUTTON} ml-auto">
          {t("Bağlantıyı kes")}
        </button>
      </div>
    {:else if open}
      <form
        class="spox-view-enter mt-3 space-y-3 rounded-xl bg-white/[0.04] p-3.5 text-[11.5px] leading-relaxed text-[#8e939f]"
        onsubmit={(e) => {
          e.preventDefault();
          void connect();
        }}
      >
        <ol class="list-decimal space-y-3 pl-4 marker:font-semibold marker:text-[#c5c9d2]">
          <li>
            {t("Kick'te Ayarlar > Developer sayfasını aç ve yeni bir uygulama oluştur. Kick bunun için iki adımlı doğrulama ister.")}
            <button
              type="button"
              onclick={() => void openExternalUrl("https://kick.com/settings/developer")}
              class="{BUTTON} mt-1.5 block"
            >
              {t("Kick sayfasını aç")}
            </button>
          </li>
          <li>
            {t("Adına \"Spox\" yaz, bu adresi \"URL Yönlendirme\" alanına yapıştır. Webhook kapalı kalsın.")}
            <div class="mt-1.5 flex flex-wrap items-center gap-2">
              <code class="rounded-lg bg-[#131418] px-2.5 py-1.5 text-[11.5px] text-[#d8dce3] select-text">{RETURN_TO}</code>
              <button type="button" onclick={() => void copyAddress()} class={BUTTON}>{t("Kopyala")}</button>
            </div>
          </li>
          <li>
            {t("\"İstenen kapsamlar\" bölümünde bu üç kutu işaretli olsun, diğerleri gerekmez:")}
            <ul class="mt-1.5 space-y-1 text-[#d8dce3]">
              {#each SCOPES as scope (scope)}
                <li class="flex gap-2"><Icon name="check" size={13} class="mt-[3px] shrink-0 text-[#5eead4]" />{scope}</li>
              {/each}
            </ul>
          </li>
          <li>{t("Uygulamayı oluştur, çıkan iki anahtarı buraya yapıştır:")}</li>
        </ol>
        <div class="flex flex-wrap gap-3">
          <label class="min-w-52 flex-1">
            <span class="mb-1 block">Client ID</span>
            <input type="text" bind:value={clientId} disabled={connecting} spellcheck="false" autocomplete="off" class="{FIELD} font-mono" />
          </label>
          <label class="min-w-52 flex-1">
            <span class="mb-1 block">Client Secret</span>
            <input
              type="password"
              bind:value={clientSecret}
              disabled={connecting}
              spellcheck="false"
              autocomplete="off"
              class="{FIELD} font-mono"
            />
          </label>
        </div>
        <p>{t("Anahtarlar yalnızca bu bilgisayarın anahtarlığında durur.")}</p>
        <div class="flex items-center justify-end gap-3">
          {#if connecting}<span>{t("Tarayıcıda açılan sayfada izin ver, gerisi kendiliğinden olur.")}</span>{/if}
          <button type="submit" disabled={connecting || !clientId.trim() || !clientSecret.trim()} class={PRIMARY}>
            {connecting ? t("İzin bekleniyor...") : t("Hesabıma bağla")}
          </button>
        </div>
      </form>
    {/if}
  {/snippet}
</SettingRow>
