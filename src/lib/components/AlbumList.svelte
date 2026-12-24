<script lang="ts">
  // The albums in the sidebar (#19). A click shows an album in the grid;
  // photos dragged from the grid onto one go into it (data-drop-album).
  // A new album or a new name is typed right in the list.
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { anchorOf } from "$lib/contextmenu";
  import { albums, type AlbumInfo } from "$lib/albums.svelte";
  import type { LogicalPosition } from "@tauri-apps/api/dpi";

  interface Props {
    /** The album shown in the grid, if any. */
    current: string | null;
    onopen: (album: AlbumInfo) => void;
    /** A name was typed for a new album. */
    oncreate: (name: string) => void;
    onrename: (album: AlbumInfo, name: string) => void;
    onmenu: (album: AlbumInfo, anchor: LogicalPosition | undefined) => void;
    /** Shows the field for a new album; the page sets it, e.g. from a menu. */
    creating: boolean;
    oncancel: () => void;
    /** The album whose name is being edited. */
    renaming: string | null;
  }

  let { current, onopen, oncreate, onrename, onmenu, creating, oncancel, renaming }: Props = $props();

  function focusField(input: HTMLInputElement) {
    input.focus();
    input.select();
  }

  let done = false;
  function onkeydown(event: KeyboardEvent, commit: (value: string) => void) {
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      done = true;
      commit((event.currentTarget as HTMLInputElement).value);
    } else if (event.key === "Escape") {
      event.preventDefault();
      done = true;
      oncancel();
    }
  }

  function onblur(event: FocusEvent, commit: (value: string) => void) {
    if (done) {
      done = false;
      return;
    }
    const value = (event.currentTarget as HTMLInputElement).value;
    if (value.trim() === "") oncancel();
    else commit(value);
  }
</script>

<ul class="albums" aria-label={t("albums.title")}>
  {#each albums.list as album (album.id)}
    <li>
      {#if renaming === album.id}
        <input
          class="field"
          type="text"
          value={album.name}
          aria-label={t("albums.renameLabel", { name: album.name })}
          spellcheck="false"
          autocomplete="off"
          {@attach focusField}
          onkeydown={(e) => onkeydown(e, (v) => onrename(album, v))}
          onblur={(e) => onblur(e, (v) => onrename(album, v))}
        />
      {:else}
        <button
          type="button"
          class={["album", { selected: current === album.id }]}
          aria-current={current === album.id ? "true" : undefined}
          data-drop-album={album.id}
          data-drop-label={album.name}
          onclick={() => onopen(album)}
          oncontextmenu={(e) => {
            e.preventDefault();
            onmenu(album, anchorOf(e, e.currentTarget));
          }}
        >
          <svg class="symbol" viewBox="0 0 16 16" aria-hidden="true">
            <rect x="2" y="3.5" width="12" height="9" rx="1.5" />
            <path d="M2 10l3-3 3 3 2-2 4 4" />
          </svg>
          <span class="name">{album.name}</span>
          <span class="count text-secondary">{formatNumber(album.count, i18n.locale)}</span>
        </button>
      {/if}
    </li>
  {/each}
  {#if creating}
    <li>
      <input
        class="field"
        type="text"
        placeholder={t("albums.newName")}
        aria-label={t("albums.newName")}
        spellcheck="false"
        autocomplete="off"
        {@attach focusField}
        onkeydown={(e) => onkeydown(e, oncreate)}
        onblur={(e) => onblur(e, oncreate)}
      />
    </li>
  {/if}
</ul>

<style>
  .albums {
    display: grid;
    gap: 1px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .album {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    min-height: 26px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius);
    background: none;
    font: inherit;
    color: var(--text);
    text-align: left;
    cursor: default;
  }

  .album:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: -1px;
  }

  .album.selected {
    background: var(--selection);
  }

  .album:global(.drop-target) {
    background: var(--selection);
    box-shadow: inset 0 0 0 var(--focus-width) var(--accent);
  }

  .symbol {
    width: 14px;
    height: 14px;
    flex: none;
    fill: none;
    stroke: var(--text-secondary);
    stroke-width: 1.2;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    font-size: var(--font-size-sm);
  }

  .field {
    width: 100%;
    min-height: 26px;
    padding: 0 var(--space-2);
    font: inherit;
    color: var(--text);
    background: var(--surface-raised);
    border: var(--border-width) solid var(--accent);
    border-radius: var(--radius);
    outline: none;
  }
</style>
