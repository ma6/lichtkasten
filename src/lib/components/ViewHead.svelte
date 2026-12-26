<script lang="ts">
  // The line at the top of every screen (#99): the way back if there is
  // one, title and a small line below it, the tools at the right. It takes
  // the place of the title bar, so dragging it moves the window ("deep":
  // everything in it but the controls). Tools that can go in a narrow
  // window hide themselves with `@container view-head (max-width: …)`.
  import type { Snippet } from "svelte";
  import BackButton from "./BackButton.svelte";

  interface Props {
    title?: string;
    /** The small line below the title. */
    subtitle?: string;
    /** More about the title, on pointing at it: a path, what is shown. */
    hint?: string;
    /** Shows the arrow back. */
    onback?: () => void;
    /** What it leads to, if that has a name. */
    backTo?: string;
    /** Right after the title. */
    beside?: Snippet;
    tools?: Snippet;
  }

  let { title = "", subtitle = "", hint, onback, backTo, beside, tools }: Props = $props();
</script>

<header class="head" data-tauri-drag-region="deep">
  {#if onback}<BackButton {onback} to={backTo} />{/if}
  {#if title}
    <div class="titles" title={hint ?? title}>
      <h1>{title}</h1>
      {#if subtitle}<p>{subtitle}</p>{/if}
    </div>
  {/if}
  {@render beside?.()}
  {#if tools}<div class="tools">{@render tools()}</div>{/if}
</header>

<style>
  .head {
    container: view-head / inline-size;
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-4);
    height: var(--head-height);
    padding: 0 var(--space-6);
    border-bottom: var(--border-width) solid var(--separator);
    user-select: none;
    -webkit-user-select: none;
    cursor: default;
  }

  .titles {
    flex: 0 1 auto;
    min-width: 0;
  }

  h1,
  p {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  h1 {
    font-size: var(--font-size-xl);
  }

  p {
    margin-top: var(--space-1);
    font-size: var(--font-size-sm);
    line-height: var(--line-height-tight);
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .tools {
    flex: none;
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: var(--space-4);
  }

  /* In a narrow window the title needs the room more. */
  @container view-head (max-width: 620px) {
    h1 {
      font-size: var(--font-size-lg);
    }

    .tools {
      gap: var(--space-2);
    }
  }
</style>
