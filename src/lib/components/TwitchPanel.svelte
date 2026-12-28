<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import { isTauriRuntime } from "../ipc/commands";
  import { getTwitch, listenTwitch, setTwitch, type TwitchSettings, type TwitchView } from "../ipc/stream";
  import { BUTTON } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import Segmented from "./Segmented.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";

  const FIELD =
    "w-full rounded-xl bg-[#131418] px-3 py-2 text-[12.5px] text-[#eceef2] placeholder-[#656a75] ring-1 ring-white/[0.06] outline-none focus:ring-white/[0.16]";

  let view = $state.raw<TwitchView | null>(null);

  onMount(() => {
    if (isTauriRuntime()) void getTwitch().then((now) => (view = now));
    const listening = listenTwitch((now) => (view = now));
    return () => void listening.then((stop) => stop());
  });

  const saved = $derived(view?.settings);
  const enabled = $derived(saved?.enabled ?? false);
  let channel = $state("");
  let command = $state("!istek");
  let open = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  let shown: TwitchSettings | undefined;
  $effect(() => {
    if (!saved || saved === shown) return;
    // News from the chat does not take away what is being typed.
    if (saved.channel !== shown?.channel) channel = saved.channel;
    if (saved.command !== shown?.command) command = saved.command;
    shown = saved;
  });

  const changed = $derived(saved && (channel.trim() !== saved.channel || command.trim() !== saved.command));
  const badge = $derived.by(() => {
    if (!enabled) return null;
    const connection = view?.connection;
    if (connection === "listening") return t("Dinleniyor");
    return connection === "noChannel" ? null : t("Bağlanıyor");
  });

  async function save(change: Partial<TwitchSettings>) {
    if (!saved) return;
    busy = true;
    error = null;
    try {
      view = await setTwitch({ ...saved, channel, command, ...change });
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  function toggle() {
    if (!enabled && !channel.trim()) {
      open = true;
      return;
    }
    void save({ enabled: !enabled });
  }
</script>

<SettingRow
  title={t("Twitch şarkı isteği")}
  {badge}
  hint={t("Sohbette {0} ile istenen şarkılar, onaylaman için çalma sırasının üstünde bekler. Hesap bağlamadan sohbeti yalnızca okur.", saved?.command ?? '!istek')}
  error={error ??
    (enabled && view?.connection === "noChannel"
      ? t("Bu adda bir kanal bulunamadı. Yazımını denetle.")
      : null)}
>
  <Toggle checked={enabled} label={t("Twitch şarkı isteği")} disabled={busy || !saved} onToggle={toggle} />
  {#snippet more()}
    {#if open || enabled}
      <form
        class="spox-view-enter mt-3 flex flex-wrap items-end gap-3 text-[11.5px] text-[#8e939f]"
        onsubmit={(e) => {
          e.preventDefault();
          void save({ enabled: true });
        }}
      >
        <label class="min-w-40 flex-1">
          <span class="mb-1 block">{t("Kanal adı")}</span>
          <input type="text" bind:value={channel} maxlength="80" spellcheck="false" placeholder={t("kanaladi")} class={FIELD} />
        </label>
        <label class="w-28">
          <span class="mb-1 block">{t("Komut")}</span>
          <input type="text" bind:value={command} maxlength="30" spellcheck="false" class={FIELD} />
        </label>
        <div>
          <span class="mb-1 block">{t("Kişi başı, saatte")}</span>
          <Segmented
            label={t("Kişi başı, saatte")}
            value={saved?.perPerson ?? 2}
            options={[1, 2, 3, 5].map((value) => ({ value, label: String(value) }))}
            disabled={busy}
            onSelect={(perPerson) => void save({ perPerson })}
          />
        </div>
        {#if changed || !enabled}
          <button type="submit" disabled={busy || !channel.trim()} class={BUTTON}>
            {enabled ? t("Kaydet") : t("Bağlan")}
          </button>
        {/if}
      </form>
    {/if}
  {/snippet}
</SettingRow>
