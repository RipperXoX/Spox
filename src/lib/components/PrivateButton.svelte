<script lang="ts">
  import { t } from "../i18n";
  import { privateSession } from "../stores/privateSession.svelte";
  import Icon from "./Icon.svelte";

  /** `size` is the one of the buttons next to it. */
  let { size = 28 }: { size?: number } = $props();

  const label = $derived(privateSession.on ? t("Gizli oturumu bitir") : t("Gizli oturum"));
</script>

<button
  type="button"
  aria-pressed={privateSession.on}
  onclick={() => void privateSession.toggle()}
  class="flex shrink-0 items-center justify-center rounded-lg transition-colors {privateSession.on
    ? 'bg-accent/15 text-accent-soft hover:bg-accent/25'
    : 'text-muted hover:bg-white/[0.07] hover:text-ink'}"
  style="width: {size}px; height: {size}px;"
  title={label}
  aria-label={label}
>
  <Icon name="eye-off" size={14} />
</button>
