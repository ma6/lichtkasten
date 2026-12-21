// The folder tree in the sidebar: the opened folder as root, its subfolders
// read only when expanded (folder.rs: list_subfolders), counts loaded in the
// background for visible folders (folder_stats). Selecting a folder shows
// its photos; the root stays. Nothing here writes to disk.

import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { SvelteMap, SvelteSet } from "svelte/reactivity";
import { folderName, openFolder, setSelection, sortByName, type FailReason } from "./folder.svelte";
import { only } from "$lib/grid/selection";

export interface Subfolder {
  name: string;
  path: string;
}

export interface FolderStat {
  path: string;
  images: number;
  videos: number;
  hasSubfolders: boolean;
  readable: boolean;
}

export type Children = Subfolder[] | "loading" | FailReason;

export interface TreeNode {
  path: string;
  name: string;
  /** 1 for the root, as aria-level. */
  level: number;
  expanded: boolean;
  /** null while unknown. */
  expandable: boolean | null;
}

export interface TreeShape {
  root: string;
  expanded: ReadonlySet<string>;
  children: ReadonlyMap<string, Children>;
  stats: ReadonlyMap<string, FolderStat>;
}

function expandableOf(path: string, shape: TreeShape): boolean | null {
  const children = shape.children.get(path);
  if (Array.isArray(children)) return children.length > 0;
  if (typeof children === "string" && children !== "loading") return false;
  const stat = shape.stats.get(path);
  return stat ? stat.hasSubfolders : null;
}

/** The tree as a flat list in display order, for rendering and keys. */
export function visibleNodes(shape: TreeShape): TreeNode[] {
  if (!shape.root) return [];
  const nodes: TreeNode[] = [];
  const visit = (path: string, name: string, level: number) => {
    const expanded = shape.expanded.has(path);
    nodes.push({ path, name, level, expanded, expandable: expandableOf(path, shape) });
    const children = shape.children.get(path);
    if (expanded && Array.isArray(children)) {
      for (const child of children) visit(child.path, child.name, level + 1);
    }
  };
  visit(shape.root, folderName(shape.root), 1);
  return nodes;
}

export type TreeAction =
  | { kind: "focus"; path: string }
  | { kind: "expand"; path: string }
  | { kind: "collapse"; path: string };

/** What a key does in the tree (ARIA tree pattern); null if nothing. */
export function keyAction(nodes: TreeNode[], current: string, key: string): TreeAction | null {
  const i = nodes.findIndex((n) => n.path === current);
  if (i < 0) return nodes.length > 0 ? { kind: "focus", path: nodes[0].path } : null;
  const node = nodes[i];
  const focus = (n: TreeNode | undefined): TreeAction | null => (n ? { kind: "focus", path: n.path } : null);
  switch (key) {
    case "ArrowDown":
      return focus(nodes[i + 1]);
    case "ArrowUp":
      return focus(nodes[i - 1]);
    case "Home":
      return focus(nodes[0]);
    case "End":
      return focus(nodes.at(-1));
    case "ArrowRight":
      if (node.expandable && !node.expanded) return { kind: "expand", path: node.path };
      if (node.expanded && nodes[i + 1]?.level === node.level + 1) return focus(nodes[i + 1]);
      return null;
    case "ArrowLeft": {
      if (node.expanded && node.level > 1) return { kind: "collapse", path: node.path };
      for (let j = i - 1; j >= 0; j--) if (nodes[j].level === node.level - 1) return focus(nodes[j]);
      return null;
    }
    default:
      return null;
  }
}

const rootState = $state({ root: "" });

export const tree = {
  /** The folder opened from outside the tree; "" when none. */
  get root(): string {
    return rootState.root;
  },
  expanded: new SvelteSet<string>(),
  children: new SvelteMap<string, Children>(),
  stats: new SvelteMap<string, FolderStat>(),
};

/** Folders whose counts were asked for, so each is asked once. */
const requested = new Set<string>();

export function resetTree(): void {
  rootState.root = "";
  tree.expanded.clear();
  tree.children.clear();
  tree.stats.clear();
  requested.clear();
}

/**
 * A folder opened from outside the tree (menu, dialog, recent, Finder,
 * drop): new root. `select` names a photo in it to point at.
 */
export function openRoot(path: string, select: string | null = null): Promise<void> {
  resetTree();
  rootState.root = path;
  void expand(path);
  const loading = openFolder(path);
  setSelection(only(select));
  return loading;
}

export async function expand(path: string): Promise<void> {
  tree.expanded.add(path);
  if (tree.children.has(path) || !isTauri()) return;
  tree.children.set(path, "loading");
  try {
    const list = await invoke<Subfolder[]>("list_subfolders", { path });
    tree.children.set(path, sortByName(list));
  } catch (reason) {
    tree.children.set(path, reason as FailReason);
  }
}

export function collapse(path: string): void {
  tree.expanded.delete(path);
}

/** Asks Rust for the counts of folders not yet known, in one call. */
/** Counts a folder again, after a photo left it or came back (#36). */
export function refreshStats(path: string): void {
  requested.delete(path);
  requestStats([path]);
}

export function requestStats(paths: string[]): void {
  const missing = paths.filter((p) => !requested.has(p));
  if (missing.length === 0 || !isTauri()) return;
  missing.forEach((p) => requested.add(p));
  const channel = new Channel<FolderStat>();
  channel.onmessage = (stat) => {
    if (requested.has(stat.path)) tree.stats.set(stat.path, stat);
  };
  void invoke("folder_stats", { paths: missing, onStat: channel });
}
