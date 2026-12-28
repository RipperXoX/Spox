<script lang="ts">
  import { t } from "../i18n";
  import { onDestroy } from "svelte";
  import { openExternalUrl, putCardIntoObs, type ObsBox, type ObsLinkResult } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { IS_MAC } from "../platform";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    link: string;
    /** The card as OBS shows it now, or null. */
    box: ObsBox | null;
    /** The box in OBS is as big as the screen, as it should be. */
    ready: boolean;
  }

  let { link, box, ready }: Props = $props();

  let copied = $state(false);
  let byHand = $state(false);
  let busy = $state(false);
  let result = $state.raw<ObsLinkResult | null>(null);
  let retry: ReturnType<typeof setTimeout> | null = null;

  // OBS names the source after this and gives a dropped link the size of its canvas.
  const dropLink = $derived(`${link}?layer-name=Spox`);
  const fitKeys = IS_MAC ? "⌘ F" : "Ctrl + F";

  onDestroy(() => {
    if (retry) clearTimeout(retry);
    retry = null;
    gone = true;
  });
  let gone = false;
  /** Spox asks again every two seconds then. */
  const waiting = $derived(result?.state === "off" || result?.state === "closed");

  async function addToObs() {
    if (busy) return;
    if (retry) clearTimeout(retry);
    busy = true;
    try {
      result = await putCardIntoObs();
    } catch (err) {
      result = { state: "failed", scene: "", hidden: 0, detail: errorMessage(err) };
    } finally {
      busy = false;
    }
    // Goes on by itself once the user has opened OBS or ticked the box there.
    if (!gone && waiting) retry = setTimeout(addToObs, 2000);
  }

  async function copyLink() {
    try {
      await navigator.clipboard.writeText(link);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      spotifyStore.showToast(t("Bağlantı kopyalanamadı"));
    }
  }

  function startDrag(e: DragEvent) {
    if (!e.dataTransfer) return;
    e.dataTransfer.effectAllowed = "copyLink";
    e.dataTransfer.setData("text/uri-list", dropLink);
    e.dataTransfer.setData("text/plain", dropLink);
  }
</script>

{#snippet step(number: number, title: string, text: string)}
  <span
    class="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-white/[0.08] text-[11px] font-semibold text-[#d8dce3] tabular-nums"
  >
    {number}
  </span>
  <div class="min-w-0">
    <div class="text-[12.5px] leading-5 font-medium text-[#eceef2]">{title}</div>
    <div class="text-[11.5px] leading-snug text-[#8e939f]">{text}</div>
  </div>
{/snippet}

{#snippet linkField()}
  <div class="mt-2 ml-7.5 flex flex-wrap items-center gap-1.5">
    <input
      type="text"
      readonly
      value={link}
      onclick={(e) => e.currentTarget.select()}
      class="h-8 min-w-40 flex-1 rounded-lg bg-white/[0.05] px-2.5 font-mono text-[11px] text-[#c5c9d2] outline-none"
      aria-label={t("OBS bağlantısı")}
    />
    <button type="button" onclick={() => void copyLink()} class={PRIMARY}>
      {copied ? t("Kopyalandı") : t("Kopyala")}
    </button>
    <button type="button" onclick={() => void openExternalUrl(link)} class={BUTTON}>{t("Tarayıcıda aç")}</button>
  </div>
{/snippet}

<div class="space-y-4">
  <div class="rounded-xl bg-white/[0.04] px-3.5 py-3">
    <div class="flex flex-wrap items-center justify-between gap-x-5 gap-y-2.5">
      <div class="min-w-0 flex-1 basis-64">
        <div class="text-[13px] font-semibold text-[#eceef2]">
          {ready ? t("Kart OBS'te hazır") : t("Kartı OBS'e Spox eklesin")}
        </div>
        <div class="mt-0.5 text-[11.5px] leading-snug text-[#8e939f]">
          {ready
            ? t("Yanlış yerde duruyorsa ya da başka bir sahneye de koymak istersen OBS'te o sahneyi açıp düğmeye bas.")
            : t("OBS'te kartı koyacağın sahneyi aç ve düğmeye bas. Kart ekranı kaplayacak boyutta eklenir, zaten varsa düzeltilir.")}
        </div>
      </div>
      <button
        type="button"
        disabled={busy && !waiting}
        onclick={() => void addToObs()}
        class={ready ? BUTTON : PRIMARY}
      >
        {ready ? t("Bu sahnede düzelt") : t("OBS'e ekle")}
      </button>
    </div>

    <div role="status">
      {#if result?.state === "added" || result?.state === "adjusted"}
        <div class="mt-2.5 flex items-start gap-2 text-[12px] leading-snug text-[#d8dce3]">
          <Icon name="check" size={14} class="mt-px shrink-0 text-[#5eead4]" />
          <div>
            {result.state === "added"
              ? t("Kart \"{0}\" sahnesine eklendi.", result.scene)
              : t("Kart \"{0}\" sahnesinde düzeltildi.", result.scene)}
            {#if result.hidden > 0}
              {t("Üst üste binmesin diye {0} eski kart gizlendi.", result.hidden)}
            {/if}
          </div>
        </div>
      {:else if result?.state === "off"}
        <div class="mt-3 space-y-2.5">
          <div class="text-[12px] font-medium text-amber-200">
            {t("OBS bağlantılara kapalı. Bir kez şunu yapman yeterli:")}
          </div>
          <div class="flex gap-2.5">
            {@render step(1, t("OBS'te Araçlar menüsünden WebSocket ayarlarını aç"), t("OBS kapalıysa önce onu aç."))}
          </div>
          <div class="flex gap-2.5">
            {@render step(
              2,
              t("En üstteki \"WebSocket sunucuyu etkinleştir\" kutusunu işaretle"),
              t("Tamam'a bas. Kart birkaç saniye içinde kendiliğinden eklenir, burada bekle.")
            )}
          </div>
        </div>
      {:else if result?.state === "closed"}
        <div class="mt-2.5 text-[12px] leading-snug text-amber-200">
          {t("OBS açık değil. Açınca kart kendiliğinden eklenir.")}
        </div>
      {:else if result?.state === "password"}
        <div class="mt-2.5 text-[12px] leading-snug text-amber-200">
          {t("OBS parolayı kabul etmedi. OBS'i kapatıp aç ve yeniden dene, olmazsa aşağıdan elle ekle.")}
        </div>
      {:else if result}
        <div class="mt-2.5 text-[12px] leading-snug text-amber-200">
          {t("Eklenemedi. Yeniden dene ya da aşağıdan elle ekle.")}
          {result.detail}
        </div>
      {/if}
    </div>

    <div class="mt-2.5 text-[11px] leading-snug text-[#787d89]">
      {t("Spox bunun için OBS'in bu bilgisayardaki bağlantı parolasını okur, saklamaz ve bir yere göndermez.")}
    </div>
  </div>

  <button
    type="button"
    aria-expanded={byHand}
    onclick={() => (byHand = !byHand)}
    class="inline-flex items-center gap-1 text-[11.5px] font-medium text-[#8e939f] transition-colors hover:text-[#eceef2]"
  >
    {t("Kendin eklemek istersen")}
    <Icon name="chevron-down" size={12} class="transition-transform {byHand ? 'rotate-180' : ''}" />
  </button>

  {#if byHand}
    <div class="spox-view-enter space-y-4">
      {#if box?.outdated}
        <div class="space-y-2.5">
          <div class="flex gap-2.5">
            {@render step(1, t("OBS'te Spox kaynağına çift tıkla"), t("Özellikler penceresi açılır."))}
          </div>
          <div class="flex gap-2.5">
            {@render step(
              2,
              t("\"Geçerli sayfanın önbelleğini yenile\" düğmesine bas"),
              t("Pencerenin en altında. Kart yeni sürümle açılır, sonraki güncellemelerde kendisi yenilenir.")
            )}
          </div>
        </div>
      {:else if box}
        <div class="space-y-2.5">
          <div class="text-[13px] font-semibold text-[#eceef2]">{t("Kaynağı ekran boyutuna getir")}</div>
          <div class="flex gap-2.5">
            {@render step(1, t("OBS'te Spox kaynağına çift tıkla"), t("Özellikler penceresi açılır."))}
          </div>
          <div class="flex gap-2.5">
            {@render step(
              2,
              t("Genişliği 1920, yüksekliği 1080 yap"),
              t("Tamam'a bas. Kart büyümez, çevresi saydam kalır. Yayın tuvalin başka boyuttaysa onu yaz.")
            )}
          </div>
          <div class="flex gap-2.5">
            {@render step(
              3,
              t("Kaynak seçiliyken {0} tuşlarına bas", fitKeys),
              t("Kaynak ekrana oturur. Bundan sonra kartın boyutunu ve yerini yalnızca buradan değiştirirsin.")
            )}
          </div>
        </div>
      {/if}

    <div>
      <div class="text-[13px] font-semibold text-[#eceef2]">{t("Sürükle bırak")}</div>
      <div class="mt-0.5 text-[11.5px] leading-snug text-[#8e939f]">
        {t("Aşağıdaki kutuyu tutup OBS'in önizleme ekranına bırak, çıkan soruya Evet de. Kart doğru boyutta eklenir.")}
      </div>
      <a
        href={dropLink}
        draggable="true"
        ondragstart={startDrag}
        onclick={(e) => e.preventDefault()}
        class="mt-2.5 flex cursor-grab items-center justify-center gap-2 rounded-xl border border-dashed border-white/[0.22] bg-white/[0.04] px-4 py-3.5 text-[12.5px] font-medium text-[#eceef2] transition-colors hover:border-[#38d9e8] hover:bg-white/[0.08] active:cursor-grabbing"
      >
        <Icon name="music" size={15} />
        {t("Spox kartı: tut ve OBS'e sürükle")}
      </a>
    </div>

    <div class="space-y-2.5">
      <div class="text-[13px] font-semibold text-[#eceef2]">{t("Ya da elle ekle")}</div>
      <div class="flex gap-2.5">
        {@render step(
          1,
          t("OBS'te Kaynaklar kutusunun altındaki + düğmesine bas"),
          t("Listeden Tarayıcı'yı seç, adına Spox yaz ve onayla.")
        )}
      </div>
      <div>
        <div class="flex gap-2.5">
          {@render step(2, t("Bağlantıyı yapıştır"), t("\"Bağlantı Adresi\" alanındaki yazıyı silip bunu koy:"))}
        </div>
        {@render linkField()}
      </div>
      <div class="flex gap-2.5">
        {@render step(
          3,
          t("Genişliği 1920, yüksekliği 1080 yap"),
          t("Tamam'a bas. Kart büyümez, çevresi saydam kalır. Yayın tuvalin başka boyuttaysa onu yaz.")
        )}
      </div>
      <div class="flex gap-2.5">
        {@render step(
          4,
          t("Bir şarkı çal"),
          t("Kart görününce yerini ve boyutunu \"Boyut ve yer\" bölümünden ayarla.")
        )}
      </div>
    </div>

    <div class="rounded-xl bg-white/[0.04] px-3.5 py-3">
      <div class="text-[12px] font-medium text-[#d8dce3]">{t("Kart görünmüyorsa")}</div>
      <ul class="mt-1 list-disc space-y-0.5 pl-4 text-[11.5px] leading-snug text-[#8e939f]">
        <li>{t("Spox açık ve bir şarkı çalıyor olmalı.")}</li>
        <li>{t("Kaynaklar listesinde Spox en üstte ve göz simgesi açık olmalı.")}</li>
        <li>{t("Kaynağın özelliklerinde \"Geçerli sayfanın önbelleğini yenile\" düğmesine bas.")}</li>
        <li>{t("Sürükleme çalışmıyorsa OBS yönetici olarak açılmış olabilir, elle ekle.")}</li>
      </ul>
    </div>
    </div>
  {/if}
</div>
