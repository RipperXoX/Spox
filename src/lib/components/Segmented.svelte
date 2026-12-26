<script lang="ts" generics="T extends string | number">
  interface Props {
    value: T;
    options: readonly { value: T; label: string }[];
    label: string;
    disabled?: boolean;
    onSelect: (value: T) => void;
  }

  let { value, options, label, disabled = false, onSelect }: Props = $props();
</script>

<div class="flex flex-wrap gap-0.5 rounded-xl bg-white/[0.05] p-1" role="group" aria-label={label}>
  {#each options as option (option.value)}
    {@const active = option.value === value}
    <button
      type="button"
      aria-pressed={active}
      {disabled}
      onclick={() => onSelect(option.value)}
      class="rounded-lg px-2.5 py-1 text-[11.5px] font-medium tabular-nums transition-colors disabled:opacity-50 {active
        ? 'bg-white/[0.1] text-[#eceef2]'
        : 'text-[#8e939f] hover:text-[#eceef2]'}"
    >
      {option.label}
    </button>
  {/each}
</div>
