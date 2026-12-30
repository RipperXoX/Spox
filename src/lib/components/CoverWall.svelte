<script lang="ts">
  import { cachedCoverUrl } from "../ipc/commands";

  let { covers }: { covers: string[] } = $props();

  /// Where in the covers each row starts, so that the same ones do not meet.
  const ROWS = [0, 5, 9, 2];
</script>

<div class="spox-cover-wall" aria-hidden="true">
  <div class="spox-cover-wall-rows">
    {#each ROWS as start, row (row)}
      <div dir="ltr" class="flex gap-3" style={`margin-left: ${row % 2 ? -64 : 0}px`}>
        {#each covers as _, i (i)}
          <img
            src={cachedCoverUrl(covers[(start + i) % covers.length], 128)}
            alt=""
            decoding="async"
            class="h-32 w-32 shrink-0 rounded-xl object-cover"
          />
        {/each}
      </div>
    {/each}
  </div>
</div>
