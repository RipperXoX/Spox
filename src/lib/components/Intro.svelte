<script lang="ts">
  import { language } from "../i18n";
  import { HELLO } from "../i18n/languages";
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import Dawn from "./Dawn.svelte";

  /** A short hello whenever the window opens. Spox starts behind it, so nothing waits for this. */
  const KEY = "spox:intro";

  // The page also loads again for another language, which is no new start.
  const isReload = sessionStorage.getItem(KEY) !== null;
  sessionStorage.setItem(KEY, "seen");

  let playing = $state(!isReload && look.intro && !look.still && !appState.welcomeOpen);

  $effect(() => {
    if (!playing) return;
    const skip = () => (playing = false);
    window.addEventListener("keydown", skip);
    // In case the animation never runs, such as in a window that nobody sees.
    const id = setTimeout(skip, 2500);
    return () => {
      window.removeEventListener("keydown", skip);
      clearTimeout(id);
    };
  });
</script>

{#if playing}
  <div
    class="intro fixed inset-0 z-[95] flex flex-col items-center justify-center overflow-hidden bg-page"
    aria-hidden="true"
    onpointerdown={() => (playing = false)}
    onanimationend={(e) => {
      if (e.target === e.currentTarget) playing = false;
    }}
  >
    <Dawn rise={2} />
    <img src="/spox-icon.png" alt="" class="logo relative h-20 w-20 rounded-[22px]" />
    <p class="hello relative mt-6 text-[44px] leading-tight font-semibold tracking-[-0.04em] text-ink">{HELLO[language]}</p>
  </div>
{/if}

<style>
  .intro {
    animation: lift 480ms cubic-bezier(0.7, 0, 0.2, 1) 1150ms forwards;
  }

  @keyframes lift {
    to {
      transform: translateY(-100%);
    }
  }

  .logo {
    animation: arrive 620ms cubic-bezier(0.2, 1.2, 0.3, 1) backwards;
  }

  @keyframes arrive {
    from {
      opacity: 0;
      transform: scale(0.5) rotate(-14deg);
    }
  }

  .hello {
    animation: rise 480ms cubic-bezier(0.22, 1, 0.36, 1) 200ms backwards;
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(24px);
    }
  }
</style>
