<script lang="ts">
  // The caption of a photo (#80), in the info panel: one field that grows
  // with the text. Return or leaving the field saves, Esc puts back what
  // was there. Line breaks are not kept; the caption is one line.
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    /** The caption now, "" for none. */
    caption: string;
    /** The folder may be written. */
    writable: boolean;
    onsave: (text: string) => void;
  }

  let { caption, writable, onsave }: Props = $props();

  let text = $state("");
  let field = $state<HTMLTextAreaElement | null>(null);
  let editing = false;

  // Another photo or a caption changed elsewhere (undo): show it, unless
  // you are typing.
  $effect(() => {
    const now = caption;
    if (!editing) text = now;
  });

  // Grows with the text instead of scrolling.
  $effect(() => {
    void text;
    if (!field) return;
    field.style.height = "auto";
    field.style.height = `${field.scrollHeight}px`;
  });

  function save() {
    editing = false;
    if (text.trim() !== caption.trim()) onsave(text);
  }

  function onkeydown(event: KeyboardEvent) {
    // Keys typed here are text, not commands of the view.
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      field?.blur();
    } else if (event.key === "Escape") {
      event.preventDefault();
      text = caption;
      editing = false;
      field?.blur();
    }
  }
</script>

<div class="caption">
  <h3 class="label">{t("caption.title")}</h3>
  {#if writable}
    <textarea
      bind:this={field}
      class="caption-input"
      rows="1"
      bind:value={text}
      placeholder={t("caption.add")}
      aria-label={t("caption.title")}
      onfocus={() => (editing = true)}
      oninput={() => (editing = true)}
      onblur={save}
      {onkeydown}
    ></textarea>
  {:else if caption}
    <p class="selectable text">{caption}</p>
  {:else}
    <p class="text-secondary hint">{t("caption.readOnly")}</p>
  {/if}
</div>

<style>
  .caption {
    display: grid;
    gap: var(--space-2);
  }

  .label {
    font-size: var(--font-size-sm);
    font-weight: normal;
    color: var(--text-secondary);
  }

  .caption-input {
    min-height: var(--control-height);
    padding: var(--space-1) var(--space-2);
    font: inherit;
    line-height: 1.35;
    color: var(--text);
    background: var(--surface-raised);
    border: var(--border-width) solid var(--border-control);
    border-radius: var(--radius);
    resize: none;
    overflow: hidden;
  }

  .caption-input:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .text {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .hint {
    margin: 0;
    font-size: var(--font-size-sm);
  }
</style>
