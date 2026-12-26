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
    ? 'bg-[#38d9e8]'
    : 'bg-white/[0.12]'}"
>
  <span
    class="inline-block h-4.5 w-4.5 rounded-full bg-white shadow-sm transition-transform duration-200 {checked
      ? 'translate-x-[22px]'
      : 'translate-x-[3px]'}"
  ></span>
</button>
