<script lang="ts">
  // The label at the pointer while photos are dragged inside the window
  // (src/lib/drag.svelte.ts).
  import { drag } from "$lib/drag.svelte";
</script>

{#if drag.source}
  <div class="drag-ghost" style:transform="translate({drag.x + 12}px, {drag.y + 12}px)" aria-hidden="true">
    {drag.source.title}
  </div>
{/if}

<style>
  .drag-ghost {
    position: fixed;
    top: 0;
    left: 0;
    z-index: 10;
    max-width: 280px;
    padding: var(--space-1) var(--space-2);
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--accent-text);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
  }
</style>
