<script lang="ts">
  import { t } from "../i18n";
  import type { BlendInvitation } from "../ipc/blend";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { blends } from "../stores/blends.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Faces from "./Faces.svelte";

  interface Props {
    /** The key in the link. */
    id: string;
    invitation: BlendInvitation;
    /** Called after an action that leaves this card behind. */
    onDone?: () => void;
  }

  let { id, invitation, onDone }: Props = $props();

  let busy = $state(false);

  const people = $derived(
    invitation.members.length > 0 ? invitation.members : invitation.inviter ? [invitation.inviter] : []
  );
  const note = $derived(
    {
      waiting: t("Bu senin davetin. Arkadaşın bağlantıyı açıp katılınca listeniz hazırlanır."),
      open: invitation.inviter
        ? t("{0} seni Blend'e davet ediyor. Zevkiniz her gün yenilenen tek bir listede birleşir.", invitation.inviter.name)
        : t("Zevkiniz her gün yenilenen tek bir listede birleşir."),
      joined: t("Bu Blend'e zaten katıldın."),
      full: t("Bu Blend dolu, yeni kişi alınmıyor."),
      gone: t("Bu Blend artık yok."),
    }[invitation.state]
  );

  async function attempt(action: () => Promise<void>) {
    if (busy) return;
    busy = true;
    try {
      await action();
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
    <Faces {people} size={48} />
    <div class="min-w-0 flex-1">
      <div class="text-[11px] font-medium text-muted">{t("Blend daveti")}</div>
      <div class="truncate text-[15px] font-semibold text-ink">{invitation.title}</div>
    </div>
  </div>
  <p class="mt-3 text-xs leading-relaxed text-dim">{note}</p>
  {#if invitation.state === "open"}
    <button type="button" disabled={busy} class="{PRIMARY} mt-3" onclick={() => attempt(() => blends.join(id))}>
      {busy ? t("Katılıyor...") : t("Katıl")}
    </button>
  {:else if invitation.state === "joined" && invitation.playlistUri}
    <button
      type="button"
      disabled={busy}
      class="{BUTTON} mt-3"
      onclick={() => attempt(() => blends.open(invitation.playlistUri!))}
    >
      {t("Blend'i Aç")}
    </button>
  {/if}
</div>
