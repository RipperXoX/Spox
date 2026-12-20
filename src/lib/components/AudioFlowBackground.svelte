<script lang="ts">
  import type { CoverTint } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";

  interface Props {
    enabled?: boolean;
  }

  let { enabled = true }: Props = $props();

  const tint = $derived<CoverTint>(appState.coverTint ?? { r: 44, g: 82, b: 96 });
  const isLight = $derived(appState.theme === "light");
  const showTheme = $derived(enabled && !appState.ecoMode);

  // Pure CSS multi-stop gradient (zero heavy GPU blur-[72px] filter cost in WebView2).
  const backdropStyle = $derived.by(() => {
    const { r, g, b } = tint;
    if (!showTheme) {
      return isLight ? "background: #f4f5f8;" : "background: #17191d;";
    }
    if (isLight) {
      return `background: radial-gradient(ellipse 85% 65% at 50% 10%, rgba(${r}, ${g}, ${b}, 0.28), transparent 72%), linear-gradient(155deg, rgba(${r}, ${g}, ${b}, 0.22) 0%, rgba(${r}, ${g}, ${b}, 0.1) 55%, rgba(244, 245, 248, 0.98) 100%);`;
    }
    const rDark = Math.round(r * 0.44);
    const gDark = Math.round(g * 0.44);
    const bDark = Math.round(b * 0.44);
    const rDeep = Math.round(r * 0.18 + 14);
    const gDeep = Math.round(g * 0.18 + 16);
    const bDeep = Math.round(b * 0.18 + 20);
    return `background: radial-gradient(ellipse 80% 60% at 50% 12%, rgba(${r}, ${g}, ${b}, 0.26), transparent 70%), linear-gradient(160deg, rgb(${rDark}, ${gDark}, ${bDark}) 0%, rgb(${rDeep}, ${gDeep}, ${bDeep}) 68%, #131519 100%);`;
  });
</script>

<div
  class="pointer-events-none absolute inset-0 overflow-hidden rounded-2xl transition-[background] duration-500"
  style={backdropStyle}
>
  <div
    class="absolute inset-0 {isLight
      ? 'bg-gradient-to-b from-white/30 via-transparent to-white/40'
      : 'bg-gradient-to-b from-black/20 via-transparent to-black/45'}"
  ></div>
</div>
