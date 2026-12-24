<script lang="ts">
  // The pages "Print…" (#82) hands to the system print dialog. Hidden on
  // screen; moved to the end of <body> so that print shows them alone.
  // Once every photo has loaded (or failed), Rust opens the print dialog.
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import PrintPage, { type PrintPhoto } from "./PrintPage.svelte";
  import { gridFor, paginate, type Orientation, type PrintLayout } from "$lib/print/layout";

  interface Props {
    photos: PrintPhoto[];
    layout: PrintLayout;
    orientation: Orientation;
    margins: boolean;
    src: (photo: PrintPhoto) => string;
    /** The print dialog was opened, or could not be. */
    ondone: (error: string | null) => void;
  }

  let { photos, layout, orientation, margins, src, ondone }: Props = $props();

  const pages = $derived(paginate(photos, layout));
  const grid = $derived(gridFor(layout, orientation));
  let loaded = 0;
  let started = false;

  /** Moves the node to the end of <body>, where `@media print` finds it. */
  function toBody(node: HTMLElement) {
    document.body.append(node);
    return () => node.remove();
  }

  function onload() {
    loaded += 1;
    if (loaded >= photos.length) void start();
  }

  async function start() {
    if (started) return;
    started = true;
    // One frame for layout, then the dialog.
    await new Promise((resolve) => requestAnimationFrame(resolve));
    try {
      if (isTauri()) await invoke("print_page");
      else window.print();
      ondone(null);
    } catch (error) {
      ondone(String(error));
    }
  }
</script>

<svelte:head>
  <!-- The paper's orientation is only a wish: the system dialog may turn it. -->
  {@html `<style>@page { size: ${orientation}; margin: 0; }</style>`}
</svelte:head>

<!-- Svelte removes this anchor, the action the pages it moved. -->
<div class="print-anchor">
<div class="print-pages" {@attach toBody}>
  {#each pages as page, i (i)}
    <section class={["page", { margins }]}>
      <PrintPage photos={page} {grid} names={layout === "sheet"} turns={layout === "two"} {src} {onload} />
    </section>
  {/each}
</div>
</div>

<style>
  .print-anchor {
    display: none;
  }

  .print-pages {
    display: none;
  }

  @media print {
    :global(body > *:not(.print-pages)) {
      display: none !important;
    }

    :global(html),
    :global(body) {
      height: auto;
      overflow: visible;
      background: var(--paper);
    }

    .print-pages {
      display: block;
    }

    .page {
      box-sizing: border-box;
      width: 100vw;
      height: 100vh;
      overflow: hidden;
      break-after: page;
      break-inside: avoid;
      background: var(--paper);
    }

    .page:last-child {
      break-after: auto;
    }

    .page.margins {
      padding: 12mm;
    }
  }
</style>
