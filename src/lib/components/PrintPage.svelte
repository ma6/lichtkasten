<script lang="ts">
  // One printed page of "Print…" (#82): the photos in their grid, with the
  // file names on a contact sheet. The dialog shows it small as a preview,
  // PrintPages gives it the paper. Always dark on white, as on paper.
  import type { Grid } from "$lib/print/layout";

  export interface PrintPhoto {
    path: string;
    modified: number | null;
    edit: string | null;
  }

  interface Props {
    photos: PrintPhoto[];
    grid: Grid;
    /** A contact sheet: small photos with their names. */
    names: boolean;
    src: (photo: PrintPhoto) => string;
    /** Two to a page follow the paper's orientation when printed. */
    turns?: boolean;
    onload?: () => void;
  }

  let { photos, grid, names, src, turns = false, onload }: Props = $props();

  const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);
</script>

<div class={["sheet", { names, turns }]} style:--cols={grid.cols} style:--rows={grid.rows}>
  {#each photos as photo (photo.path)}
    <figure>
      <img src={src(photo)} alt="" draggable="false" {onload} onerror={onload} />
      {#if names}<figcaption>{nameOf(photo.path)}</figcaption>{/if}
    </figure>
  {/each}
</div>

<style>
  .sheet {
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
    gap: 4%;
    width: 100%;
    height: 100%;
    color: var(--paper-text);
    background: var(--paper);
  }

  .sheet.names {
    gap: 2%;
  }

  figure {
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 2px;
    min-width: 0;
    min-height: 0;
    margin: 0;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  figcaption {
    overflow: hidden;
    font-size: 7pt;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @media print and (orientation: landscape) {
    .sheet.turns {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      grid-template-rows: minmax(0, 1fr);
    }
  }

  @media print and (orientation: portrait) {
    .sheet.turns {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: repeat(2, minmax(0, 1fr));
    }
  }
</style>
