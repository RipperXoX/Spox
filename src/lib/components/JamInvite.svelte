<script lang="ts">
  import { t } from "../i18n";
  import type { Jam } from "../ipc/together";
  import { PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { jamStore } from "../stores/jam.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Faces from "./Faces.svelte";

  interface Props {
    /** The key in the link. */
    token: string;
    jam: Jam;
    /** Called after an action that leaves this card behind. */
    onDone?: () => void;
  }

  let { token, jam, onDone }: Props = $props();

  let busy = $state(false);

  const host = $derived(jam.members.find((member) => member.isHost));
  const joined = $derived(jamStore.current?.id === jam.id);

  async function join() {
    if (busy) return;
    busy = true;
    try {
      if (!joined) await jamStore.join(token);
      jamStore.show();
      onDone?.();
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    } finally {
      busy = false;
    }
  }
</script>

<div class="rounded-2xl bg-white/[0.04] p-4 ring-1 ring-white/[0.07]">
  <div class="flex items-center gap-3.5">
    <Faces people={jam.members} size={48} />
    <div class="min-w-0 flex-1">
      <div class="text-[11px] font-medium text-muted">{t("Jam daveti")}</div>
      <div dir="auto" class="truncate text-[15px] font-semibold text-ink">
        {host ? t("{0} ile Jam", host.name) : "Jam"}
      </div>
    </div>
  </div>
  <p class="mt-3 text-xs leading-relaxed text-dim">
    {joined
      ? t("Bu Jam'desin.")
      : t("Aynı müziği sen de kendi cihazında duyarsın. Seçtiğin, eklediğin ve geçtiğin şarkılar herkes için geçerlidir.")}
  </p>
  <button type="button" disabled={busy} class="{PRIMARY} mt-3" onclick={() => void join()}>
    {joined ? t("Jam'i Aç") : busy ? t("Katılıyor...") : t("Katıl")}
  </button>
</div>
