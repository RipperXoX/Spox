<script lang="ts">
  import { language, locale, t } from "../i18n";
  import { HELLO, type Language } from "../i18n/languages";
  import { onMount } from "svelte";
  import { look } from "../stores/look.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";

  /** The hello of the home page. A click on it says hello in the next language. */

  let now = $state(new Date());
  onMount(() => {
    const id = setInterval(() => (now = new Date()), 60_000);
    return () => clearInterval(id);
  });

  const hour = $derived(now.getHours());
  const words = $derived(
    hour < 5 ? t("İyi geceler") : hour < 12 ? t("Günaydın") : hour < 18 ? t("İyi günler") : t("İyi akşamlar")
  );
  const name = $derived(spotifyStore.user?.displayName);
  const date = $derived(new Intl.DateTimeFormat(locale, { weekday: "long", day: "numeric", month: "long" }).format(now));

  const others = (Object.keys(HELLO) as Language[]).filter((code) => code !== language);
  let turn = $state(-1);
  const hello = $derived(turn < 0 ? words : HELLO[others[turn]]);
</script>

<div class="min-w-0 {look.pageIsLow ? 'flex flex-wrap items-baseline gap-x-3' : ''}">
  <h1 dir="auto" class="{look.pageIsLow ? 'text-[24px]' : 'text-[34px]'} leading-tight font-semibold tracking-[-0.03em] text-ink">
    <button
      type="button"
      onclick={() => (turn = turn + 1 === others.length ? -1 : turn + 1)}
      title={t("Başka dilde selam ver")}
      class="rounded-lg font-[inherit] tracking-[inherit] outline-none focus-visible:ring-2 focus-visible:ring-accent"
      >{#key hello}<span class="spox-hello inline-block" lang={turn < 0 ? undefined : others[turn]}>{hello}</span>{/key}</button
    >{#if name}<span class="text-mid">, {name}</span>{/if}
  </h1>
  <p dir="auto" class="mt-0.5 text-[13px] text-mid">{date}</p>
</div>
