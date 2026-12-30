<script lang="ts">
  interface Props {
    checked: boolean;
    label: string;
    disabled?: boolean;
    onToggle: () => void;
  }

  let { checked, label, disabled = false, onToggle }: Props = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={onToggle}
  class="relative inline-flex h-6 w-11 shrink-0 items-center rounded-full transition-colors duration-200 disabled:opacity-50 {checked
    ? 'bg-accent ring-1 ring-black/10 ring-inset'
    : 'bg-white/[0.12]'}"
>
  <span
    class="inline-block h-4.5 w-4.5 rounded-full shadow-sm transition duration-200 {checked
      ? 'translate-x-[22px] rtl:-translate-x-[22px] bg-[var(--spox-on-accent)]'
      : 'translate-x-[3px] rtl:-translate-x-[3px] bg-white'}"
  ></span>
</button>
