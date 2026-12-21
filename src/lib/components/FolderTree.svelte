<script lang="ts">
  // The folder tree (ARIA tree pattern with a roving tabindex). The
  // selection follows the focus, as in the Finder sidebar; reading the
  // newly selected folder waits for a short pause, so holding ↓ does not
  // read every folder on the way.
  import { tick } from "svelte";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { folder, openFolder } from "$lib/folder/folder.svelte";
  import { collapse, expand, keyAction, requestStats, tree, visibleNodes, type TreeNode } from "$lib/folder/tree.svelte";

  const SELECT_DELAY_MS = 150;

  let list = $state<HTMLUListElement>();
  let focused = $state("");
  let timer: ReturnType<typeof setTimeout> | undefined;

  const nodes = $derived(visibleNodes(tree));
  // The selected folder is the one the content shows.
  const selected = $derived(folder.path);
  // Tab lands on the selection; keys move from wherever the focus is.
  const tabStop = $derived(nodes.some((n) => n.path === focused) ? focused : selected);

  $effect(() => requestStats(nodes.map((n) => n.path)));

  function count(node: TreeNode): number | null {
    const stat = tree.stats.get(node.path);
    return stat ? stat.images + stat.videos : null;
  }

  function noAccess(node: TreeNode): boolean {
    const children = tree.children.get(node.path);
    return tree.stats.get(node.path)?.readable === false || (typeof children === "string" && children !== "loading");
  }

  function label(node: TreeNode): string {
    if (noAccess(node)) return `${node.name}, ${t("tree.noAccess")}`;
    const n = count(node);
    if (n === null) return node.name;
    return `${node.name}, ${t("tree.items", { count: n, n: formatNumber(n, i18n.locale) })}`;
  }

  function select(path: string, delay = 0) {
    focused = path;
    clearTimeout(timer);
    if (path === folder.path) return;
    if (delay === 0) void openFolder(path);
    else timer = setTimeout(() => void openFolder(path), delay);
  }

  function toggle(node: TreeNode) {
    if (node.expanded) collapse(node.path);
    else void expand(node.path);
  }

  async function focusRow(path: string) {
    await tick();
    list?.querySelector<HTMLElement>(`[data-path="${CSS.escape(path)}"]`)?.focus();
  }

  function onKeydown(event: KeyboardEvent, node: TreeNode) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      select(node.path);
      return;
    }
    const action = keyAction(nodes, node.path, event.key);
    if (!action) return;
    event.preventDefault();
    if (action.kind === "expand") void expand(action.path);
    else if (action.kind === "collapse") collapse(action.path);
    else {
      select(action.path, SELECT_DELAY_MS);
      void focusRow(action.path);
    }
  }
</script>

<ul class="tree" role="tree" aria-label={t("tree.label")} bind:this={list}>
  {#each nodes as node (node.path)}
    <li
      role="treeitem"
      class={["row", { selected: node.path === selected }]}
      aria-level={node.level}
      aria-expanded={node.expandable ? node.expanded : undefined}
      aria-selected={node.path === selected}
      aria-label={label(node)}
      tabindex={node.path === tabStop ? 0 : -1}
      data-path={node.path}
      style:--level={node.level - 1}
      onclick={() => select(node.path)}
      onkeydown={(e) => onKeydown(e, node)}
      onfocus={() => (focused = node.path)}
    >
      <!-- Mouse only; the keyboard uses → and ←. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <span
        class={["disclosure", { open: node.expanded }]}
        aria-hidden="true"
        onclick={(e) => {
          e.stopPropagation();
          if (node.expandable) toggle(node);
        }}
      >
        {#if node.expandable}›{/if}
      </span>
      <span class="name">{node.name}</span>
      {#if noAccess(node)}
        <span class="meta">{t("tree.noAccess")}</span>
      {:else if count(node) !== null}
        <span class="meta">{formatNumber(count(node) ?? 0, i18n.locale)}</span>
      {/if}
    </li>
  {/each}
</ul>

<style>
  .tree {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 1px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    min-height: 26px;
    padding-inline: calc(var(--space-3) * var(--level)) var(--space-2);
    border-radius: var(--radius);
    cursor: default;
    user-select: none;
  }

  .row:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: -1px;
  }

  .row.selected {
    background: var(--selection);
  }

  .disclosure {
    flex: none;
    width: 1em;
    text-align: center;
    color: var(--text-secondary);
    transition: transform var(--duration-fast) var(--easing);
  }

  .disclosure.open {
    transform: rotate(90deg);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    flex: none;
    font-size: var(--font-size-sm);
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  @media (prefers-reduced-motion: reduce) {
    .disclosure {
      transition: none;
    }
  }
</style>
