<script lang="ts">
  // One folder tree of the sidebar (ARIA tree pattern with a roving
  // tabindex): the saved folders or the recent ones as roots (#10). The
  // selection follows the focus, as in the Finder sidebar; reading the
  // newly selected folder waits for a short pause, so holding ↓ does not
  // read every folder on the way. Right-click or ⇧F10 opens a context
  // menu; saved roots can be dragged into another order.
  import { tick, untrack } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { SEPARATOR, anchorOf, isMenuKey, popup, type MenuEntry } from "$lib/contextmenu";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { announce } from "$lib/announcer.svelte";
  import { folder, openFolder } from "$lib/folder/folder.svelte";
  import { drag as photoDrag } from "$lib/drag.svelte";
  import { startOver } from "$lib/nav/nav.svelte";
  import { cleanupRequest } from "$lib/cleanup.svelte";
  import { covered, linkRequest } from "$lib/nextcloud.svelte";
  import { addPhotoFolder, inPhotoFolders } from "$lib/photo-folders.svelte";
  import {
    collapse,
    expand,
    isSaved,
    keyAction,
    requestStats,
    tree,
    visibleNodes,
    type TreeNode,
    type TreeRoot,
  } from "$lib/folder/tree.svelte";

  interface Props {
    roots: TreeRoot[];
    label: string;
    /** Saved roots can be moved; recent ones removed from the list. */
    kind: "saved" | "recent";
    /** The open folder was chosen again: its grid, whatever covers it (#98). */
    oncurrent: () => void;
  }

  let { roots, label: treeLabel, kind, oncurrent }: Props = $props();

  const SELECT_DELAY_MS = 150;
  /** Pixels the pointer must travel before a press becomes a drag. */
  const DRAG_THRESHOLD = 4;

  let list = $state<HTMLUListElement>();
  let focused = $state("");
  let timer: ReturnType<typeof setTimeout> | undefined;

  const nodes = $derived(visibleNodes({ ...tree, roots }));
  // The selected folder is the one the content shows.
  const selected = $derived(folder.path);
  // Tab lands on the selection, else on the first folder.
  const tabStop = $derived(
    nodes.some((n) => n.path === focused) ? focused : nodes.some((n) => n.path === selected) ? selected : nodes[0]?.path,
  );

  $effect(() => requestStats(nodes.filter((n) => n.available).map((n) => n.path)));

  function count(node: TreeNode): number | null {
    const stat = tree.stats.get(node.path);
    return stat ? stat.images + stat.videos : null;
  }

  function noAccess(node: TreeNode): boolean {
    const children = tree.children.get(node.path);
    return tree.stats.get(node.path)?.readable === false || (typeof children === "string" && children !== "loading");
  }

  function label(node: TreeNode): string {
    if (!node.available) return `${node.name}, ${t("recent.unavailable")}`;
    if (noAccess(node)) return `${node.name}, ${t("tree.noAccess")}`;
    const n = count(node);
    if (n === null) return node.name;
    return `${node.name}, ${t("tree.items", { count: n, n: formatNumber(n, i18n.locale) })}`;
  }

  function select(path: string, delay = 0) {
    focused = path;
    clearTimeout(timer);
    const open = () => {
      if (path === folder.path) {
        oncurrent();
        return;
      }
      startOver();
      void openFolder(path);
    };
    if (delay === 0) open();
    else timer = setTimeout(open, delay);
  }

  // A folder springs open when photos are held over it (#76), as in the
  // Finder, and stays open afterwards.
  const SPRING_MS = 700;
  const springPath = $derived(photoDrag.target?.kind === "folder" ? photoDrag.target.path : null);
  $effect(() => {
    const path = springPath;
    if (!path) return;
    const node = untrack(() => nodes.find((n) => n.path === path));
    if (!node?.expandable || node.expanded) return;
    const timer = setTimeout(() => void expand(path), SPRING_MS);
    return () => clearTimeout(timer);
  });

  function toggle(node: TreeNode) {
    if (node.expanded) collapse(node.path);
    else void expand(node.path);
  }

  async function focusRow(path: string) {
    await tick();
    list?.querySelector<HTMLElement>(`[data-path="${CSS.escape(path)}"]`)?.focus();
  }

  function onKeydown(event: KeyboardEvent, node: TreeNode) {
    if (isMenuKey(event)) {
      event.preventDefault();
      void openMenu(node, event);
      return;
    }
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

  // --- Context menu ---------------------------------------------------

  const rootPaths = $derived(roots.map((r) => r.path));

  async function move(path: string, delta: number) {
    const order = [...rootPaths];
    const from = order.indexOf(path);
    const to = from + delta;
    if (from < 0 || to < 0 || to >= order.length) return;
    order.splice(to, 0, ...order.splice(from, 1));
    await invoke("reorder_saved", { paths: order });
    announce(t("sidebar.moved", { name: roots[from].label, n: to + 1, total: order.length }));
    void focusRow(path);
  }

  async function openMenu(node: TreeNode, event: MouseEvent | KeyboardEvent) {
    event.preventDefault();
    if (!isTauri()) return;
    const saved = isSaved(node.path);
    const isRoot = node.level === 1;
    const index = rootPaths.indexOf(node.path);
    const run = (command: string) => () =>
      void invoke(command, { paths: [node.path] }).catch((e) => console.error(command, e));
    const linkable = node.available && (await covered(node.path));
    const items: MenuEntry[] = [
      { text: t("menu.open"), enabled: node.available, action: () => select(node.path) },
      node.expanded
        ? { text: t("menu.collapse"), action: () => collapse(node.path) }
        : { text: t("menu.expand"), enabled: node.available && node.expandable !== false, action: () => void expand(node.path) },
      {
        text: t("cleanup.menu"),
        enabled: node.available,
        action: () => {
          cleanupRequest.path = node.path;
          if (folder.path === node.path) return;
          startOver();
          void openFolder(node.path);
        },
      },
      SEPARATOR,
      {
        text: saved ? t("sidebar.unsave") : t("sidebar.save"),
        action: () => void invoke(saved ? "unsave_folder" : "save_folder", { path: node.path }),
      },
      {
        text: t("photoFolders.addThis"),
        enabled: !inPhotoFolders(node.path),
        action: () => void addPhotoFolder(node.path),
      },
      { text: t("sidebar.reveal"), enabled: node.available, action: run("reveal_paths") },
      { text: t("menu.copyPath"), action: run("copy_paths") },
      ...(linkable ? [{ text: t("nextcloud.copyLink"), action: () => (linkRequest.path = node.path) }] : []),
    ];
    if (kind === "saved" && isRoot) {
      items.push(
        SEPARATOR,
        { text: t("sidebar.moveUp"), enabled: index > 0, action: () => void move(node.path, -1) },
        { text: t("sidebar.moveDown"), enabled: index < rootPaths.length - 1, action: () => void move(node.path, 1) },
      );
    }
    if (kind === "recent" && isRoot) {
      items.push(SEPARATOR, {
        text: t("sidebar.removeRecent"),
        action: () => void invoke("remove_recent_folder", { path: node.path }),
      });
    }
    const row = list?.querySelector(`[data-path="${CSS.escape(node.path)}"]`);
    await popup(items, anchorOf(event, row));
  }

  // --- Dragging saved folders into another order ----------------------

  let drag = $state<{ path: string; startY: number; active: boolean; target: number } | null>(null);
  let suppressClick = false;

  function rootRows(): HTMLElement[] {
    return [...(list?.querySelectorAll<HTMLElement>("[data-root]") ?? [])];
  }

  function onpointerdown(event: PointerEvent, node: TreeNode) {
    if (kind !== "saved" || node.level !== 1 || event.button !== 0) return;
    drag = { path: node.path, startY: event.clientY, active: false, target: rootPaths.indexOf(node.path) };
    // On the window, not by pointer capture: capture would take the click
    // away from the disclosure triangle.
    window.addEventListener("pointermove", onpointermove);
    window.addEventListener("pointerup", onpointerup, { once: true });
  }

  function onpointermove(event: PointerEvent) {
    if (!drag) return;
    if (!drag.active && Math.abs(event.clientY - drag.startY) < DRAG_THRESHOLD) return;
    drag.active = true;
    // The gap the pointer is in: before the first root whose middle is below it.
    const rows = rootRows();
    const index = rows.findIndex((row) => {
      const box = row.getBoundingClientRect();
      return event.clientY < box.top + box.height / 2;
    });
    drag.target = index < 0 ? rows.length : index;
  }

  function onpointerup() {
    window.removeEventListener("pointermove", onpointermove);
    if (!drag) return;
    const { path, active, target } = drag;
    drag = null;
    if (!active) return;
    suppressClick = true;
    const order = rootPaths.filter((p) => p !== path);
    const from = rootPaths.indexOf(path);
    order.splice(target > from ? target - 1 : target, 0, path);
    if (order.join("\n") !== rootPaths.join("\n")) void invoke("reorder_saved", { paths: order });
  }

  /** Where the drop line goes: above this root, or below the last one. */
  function dropLine(node: TreeNode): "before" | "after" | null {
    if (!drag?.active || node.level !== 1) return null;
    const index = rootPaths.indexOf(node.path);
    if (drag.target === index) return "before";
    if (drag.target === rootPaths.length && index === rootPaths.length - 1) return "after";
    return null;
  }

  function onclick(node: TreeNode) {
    if (suppressClick) {
      suppressClick = false;
      return;
    }
    select(node.path);
  }
</script>

<ul class="tree" role="tree" aria-label={treeLabel} bind:this={list}>
  {#each nodes as node (node.path)}
    <li
      role="treeitem"
      class={[
        "row",
        {
          selected: node.path === selected,
          unavailable: !node.available,
          dragging: drag?.active && drag.path === node.path,
          "drop-before": dropLine(node) === "before",
          "drop-after": dropLine(node) === "after",
        },
      ]}
      aria-level={node.level}
      aria-expanded={node.expandable ? node.expanded : undefined}
      aria-selected={node.path === selected}
      aria-label={label(node)}
      tabindex={node.path === tabStop ? 0 : -1}
      title={node.level === 1 ? node.path : undefined}
      data-path={node.path}
      data-root={node.level === 1 ? "" : undefined}
      data-drop-folder={node.available ? node.path : undefined}
      style:--level={node.level - 1}
      onclick={() => onclick(node)}
      onkeydown={(e) => onKeydown(e, node)}
      onfocus={() => (focused = node.path)}
      oncontextmenu={(e) => void openMenu(node, e)}
      onpointerdown={(e) => onpointerdown(e, node)}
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
      {#if !node.available}
        <span class="meta">{t("recent.unavailable")}</span>
      {:else if noAccess(node)}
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

  /* Photos dragged from the grid onto this folder (#27). */
  .row:global(.drop-target) {
    background: var(--selection);
    box-shadow: inset 0 0 0 var(--focus-width) var(--accent);
  }

  .row.selected {
    background: var(--selection);
  }

  .row.unavailable .name {
    color: var(--text-secondary);
  }

  .row.dragging {
    opacity: 0.5;
  }

  /* Where a dragged saved folder will land. */
  .row.drop-before {
    box-shadow: inset 0 2px 0 var(--accent);
  }

  .row.drop-after {
    box-shadow: inset 0 -2px 0 var(--accent);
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
