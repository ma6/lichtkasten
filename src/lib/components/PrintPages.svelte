<script lang="ts">
  // The pages "Print…" (#82) hands to the system print dialog. Hidden on
  // screen; moved to the end of <body> so that print shows them alone.
  // WebKit prints at the paper's width, but `vh` and `orientation` in CSS
  // describe the window: so Rust sets the orientation and tells the paper's
  // shape, and each page is as wide as the paper and as tall as its shape.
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
  /** The paper in points, once Rust has said. */
  let paper = $state<[number, number] | null>(null);
  // A hair shorter than the paper, so rounding never spills onto a new page.
  const shape = $derived(paper ? `${paper[0]} / ${paper[1] - 2}` : "");
  /** 12 mm of the paper's width; padding in % refers to the width. */
  const margin = $derived(paper ? `${(12 / ((paper[0] / 72) * 25.4)) * 100}%` : "0");

  $effect(() => {
    const landscape = orientation === "landscape";
    if (!isTauri()) {
      paper = landscape ? [842, 595] : [595, 842];
      return;
    }
    invoke<[number, number]>("print_paper", { landscape })
      .then((size) => (paper = size))
      .catch((error) => ondone(String(error)));
  });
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
  {@html `<style>@page { margin: 0; }</style>`}
</svelte:head>

<!-- Svelte removes this anchor, the action the pages it moved. -->
<div class="print-anchor">
<div class="print-pages" {@attach toBody}>
  {#if paper}
    {#each pages as page, i (i)}
      <section class="page" style:aspect-ratio={shape} style:padding={margins ? margin : "0"}>
        <PrintPage photos={page} {grid} names={layout === "sheet"} {src} {onload} />
      </section>
    {/each}
  {/if}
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
      width: 100%;
      overflow: hidden;
      break-after: page;
      break-inside: avoid;
      background: var(--paper);
    }

    .page:last-child {
      break-after: auto;
    }
  }
</style>
