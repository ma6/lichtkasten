<script lang="ts">
  // Tags of the photo or the selected photos (#16), in the info panel: one
  // chip per tag, a field to add one. Return or a comma adds what was
  // typed, ⌫ in the empty field removes the last chip. Suggestions are the
  // tags used in the folders Lichtkasten knows (index.rs).
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    /** Tags all the photos have. */
    tags: string[];
    /** Some photos have further tags. */
    partial: boolean;
    /** Tags may be changed (the folder may be written). */
    writable: boolean;
    onadd: (tag: string) => void;
    onremove: (tag: string) => void;
  }

  let { tags, partial, writable, onadd, onremove }: Props = $props();

  let text = $state("");
  let suggestions = $state<string[]>([]);
  const listId = `tags-${Math.random().toString(36).slice(2)}`;

  async function loadSuggestions() {
    if (!isTauri()) return;
    const known = await invoke<{ tag: string; count: number }[]>("known_tags");
    suggestions = known.map((k) => k.tag);
  }

  function add() {
    const tag = text.trim().replace(/,$/, "").trim();
    text = "";
    if (tag !== "") onadd(tag);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" || event.key === ",") {
      event.preventDefault();
      add();
    } else if (event.key === "Backspace" && text === "" && tags.length > 0) {
      event.preventDefault();
      onremove(tags[tags.length - 1]);
    } else if (event.key === "Escape" && text !== "") {
      event.stopPropagation();
      text = "";
    }
  }
</script>

<div class="tags">
  <h3 class="label">{t("tags.title")}</h3>
  {#if tags.length > 0}
    <ul class="chips" aria-label={t("tags.title")}>
      {#each tags as tag (tag)}
        <li class="chip">
          <span class="selectable">{tag}</span>
          {#if writable}
            <button type="button" class="remove" aria-label={t("tags.remove", { tag })} title={t("tags.remove", { tag })} onclick={() => onremove(tag)}>
              <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M3 3l6 6M9 3l-6 6" /></svg>
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if partial}<p class="text-secondary hint">{t("tags.partial")}</p>{/if}
  {#if writable}
    <input
      class="tag-input"
      type="text"
      bind:value={text}
      placeholder={t("tags.add")}
      aria-label={t("tags.add")}
      list={listId}
      spellcheck="false"
      autocomplete="off"
      onfocus={() => void loadSuggestions()}
      {onkeydown}
      onblur={add}
    />
    <datalist id={listId}>
      {#each suggestions.filter((s) => !tags.some((t) => t.toLowerCase() === s.toLowerCase())) as s (s)}
        <option value={s}></option>
      {/each}
    </datalist>
  {:else if tags.length === 0}
    <p class="text-secondary hint">{t("tags.none")}</p>
  {/if}
</div>

<style>
  .tags {
    display: grid;
    gap: var(--space-2);
  }

  .label {
    font-size: var(--font-size-sm);
    font-weight: normal;
    color: var(--text-secondary);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    max-width: 100%;
    padding: 2px var(--space-2);
    border-radius: 999px;
    background: var(--surface-sunken);
    border: var(--border-width) solid var(--separator);
  }

  .chip span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .remove {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    margin-right: -4px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text-secondary);
  }

  .remove:hover {
    background: var(--separator);
    color: var(--text);
  }

  .remove:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  .remove svg {
    width: 10px;
    height: 10px;
    stroke: currentColor;
    stroke-width: 1.5;
  }

  .tag-input {
    min-height: var(--control-height);
    padding: 0 var(--space-2);
    font: inherit;
    color: var(--text);
    background: var(--surface-raised);
    border: var(--border-width) solid var(--border-control);
    border-radius: var(--radius);
  }

  .tag-input:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .hint {
    font-size: var(--font-size-sm);
  }
</style>
