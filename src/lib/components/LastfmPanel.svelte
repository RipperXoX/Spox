<script lang="ts">
  import { fromEngine, t } from "../i18n";
  import { onMount } from "svelte";
  import { openExternalUrl } from "../ipc/commands";
  import { cancelLastfm, connectLastfm, disconnectLastfm, getLastfm, type LastfmView } from "../ipc/stream";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { spotifyStore } from "../stores/spotify.svelte";
  import SettingRow from "./SettingRow.svelte";

  const FIELD =
    "w-full rounded-xl bg-[#131418] px-3 py-2 font-mono text-[12px] text-[#eceef2] placeholder-[#656a75] ring-1 ring-white/[0.06] outline-none focus:ring-white/[0.16]";

  let view = $state.raw<LastfmView>({ name: null, waiting: 0, error: null });
  let open = $state(false);
  let key = $state("");
  let secret = $state("");
  let connecting = $state(false);
  let error = $state<string | null>(null);

  onMount(() => {
    const look = () => void getLastfm().then((now) => (view = now));
    look();
    const timer = setInterval(look, 15_000);
    return () => clearInterval(timer);
  });

  async function connect() {
    connecting = true;
    error = null;
    try {
      view = await connectLastfm(key, secret);
      key = secret = "";
      open = false;
      spotifyStore.showToast(t("Last.fm hesabı bağlandı: {0}", view.name));
    } catch (err) {
      if (connecting) error = errorMessage(err);
    } finally {
      connecting = false;
    }
  }

  function stop() {
    connecting = false;
    open = false;
    void cancelLastfm();
  }

  async function disconnect() {
    view = await disconnectLastfm();
  }
</script>

<SettingRow
  title="Last.fm"
  badge={view.name}
  hint={view.name
    ? view.waiting > 0
      ? t("{0} dinleme gönderilmeyi bekliyor.", view.waiting)
      : t("Dinlediklerin hesabına işleniyor.")
    : t("Dinlediklerini Last.fm hesabına işler. İnternet yokken biriktirir, sonra gönderir.")}
  error={error ?? fromEngine(view.error ?? "")}
>
  {#if view.name}
    <button type="button" onclick={() => void disconnect()} class={BUTTON}>{t("Bağlantıyı kes")}</button>
  {:else}
    <button type="button" aria-expanded={open} onclick={() => (open ? stop() : (open = true))} class={BUTTON}>
      {open ? t("Vazgeç") : t("Bağla")}
    </button>
  {/if}
  {#snippet more()}
    {#if open && !view.name}
      <form
        class="spox-view-enter mt-3 space-y-3 rounded-xl bg-white/[0.04] p-3.5 text-[11.5px] leading-relaxed text-[#8e939f]"
        onsubmit={(e) => {
          e.preventDefault();
          void connect();
        }}
      >
        <p>
          {t("Last.fm her program için ayrı bir anahtar ister. Açılan sayfada ad olarak \"Spox\" yazıp formu gönder, çıkan API key ve shared secret'ı buraya yapıştır. Anahtar yalnızca bu bilgisayarın anahtarlığında durur.")}
        </p>
        <button
          type="button"
          onclick={() => void openExternalUrl("https://www.last.fm/api/account/create")}
          class={BUTTON}
        >
          {t("Last.fm'den anahtar al")}
        </button>
        <div class="flex flex-wrap gap-3">
          <label class="min-w-52 flex-1">
            <span class="mb-1 block">API key</span>
            <input type="text" bind:value={key} disabled={connecting} spellcheck="false" autocomplete="off" class={FIELD} />
          </label>
          <label class="min-w-52 flex-1">
            <span class="mb-1 block">Shared secret</span>
            <input
              type="password"
              bind:value={secret}
              disabled={connecting}
              spellcheck="false"
              autocomplete="off"
              class={FIELD}
            />
          </label>
        </div>
        <div class="flex items-center justify-end gap-3">
          {#if connecting}<span>{t("Tarayıcıda açılan sayfada izin ver, gerisi kendiliğinden olur.")}</span>{/if}
          <button type="submit" disabled={connecting || !key.trim() || !secret.trim()} class={PRIMARY}>
            {connecting ? t("İzin bekleniyor...") : t("Hesabıma bağla")}
          </button>
        </div>
      </form>
    {/if}
  {/snippet}
</SettingRow>
