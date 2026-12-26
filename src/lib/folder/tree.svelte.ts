// The folder trees in the sidebar (#9, #10): saved folders and recently
// opened ones as roots, their subfolders read only when expanded (folder.rs:
// list_subfolders), counts loaded in the background for visible folders
// (folder_stats). Selecting a folder shows its photos. Nothing here writes
// to disk; the lists themselves live in Rust (recent.rs, saved.rs).

import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { SvelteMap, SvelteSet } from "svelte/reactivity";
import { openFolder, setSelection, sortByName, type FailReason, type RecentFolder } from "./folder.svelte";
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

/** A saved or recent folder at the top of a tree. */
export interface TreeRoot {
  path: string;
  /** The folder's name, with its parent's when two share it (recent.rs labels). */
  label: string;
  /** False while its disk is not plugged in: shown, never deleted. */
  available: boolean;
}

export interface TreeNode {
  path: string;
  name: string;
  /** False for a root whose folder is not there right now. */
  available: boolean;
  /** 1 for the root, as aria-level. */
  level: number;
  expanded: boolean;
  /** null while unknown. */
  expandable: boolean | null;
}

export interface TreeShape {
  roots: readonly TreeRoot[];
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

/** The trees as one flat list in display order, for rendering and keys. */
export function visibleNodes(shape: TreeShape): TreeNode[] {
  const nodes: TreeNode[] = [];
  // A recent folder can also sit inside another one that is expanded: it
  // is listed once, at its first place, so paths stay unique (#40).
  const seen = new Set<string>();
  const visit = (path: string, name: string, level: number) => {
    if (seen.has(path)) return;
    seen.add(path);
    const expanded = shape.expanded.has(path);
    nodes.push({ path, name, available: true, level, expanded, expandable: expandableOf(path, shape) });
    const children = shape.children.get(path);
    if (expanded && Array.isArray(children)) {
      for (const child of children) visit(child.path, child.name, level + 1);
    }
  };
  for (const root of shape.roots) {
    if (root.available) visit(root.path, root.label, 1);
    else if (!seen.has(root.path) && seen.add(root.path)) nodes.push({ path: root.path, name: root.label, available: false, level: 1, expanded: false, expandable: false });
  }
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

const lists = $state({ saved: [] as RecentFolder[], recent: [] as RecentFolder[] });

export const tree = {
  /** Saved folders, in your order. */
  get saved(): RecentFolder[] {
    return lists.saved;
  },
  /** Recently opened folders, newest first, without the saved ones. */
  get recent(): RecentFolder[] {
    return lists.recent;
  },
  /** The recent folders the sidebar shows: only those that are there now (#109). */
  get recentShown(): RecentFolder[] {
    return lists.recent.filter((r) => r.available);
  },
  expanded: new SvelteSet<string>(),
  children: new SvelteMap<string, Children>(),
  stats: new SvelteMap<string, FolderStat>(),
};

/** Folders whose counts were asked for, so each is asked once. */
const requested = new Set<string>();

/** Whether `path` is a saved folder. */
export function isSaved(path: string): boolean {
  return lists.saved.some((f) => f.path === path);
}

/** Reads both lists from Rust; after start and on recent:// and saved:// events. */
export async function loadSidebar(): Promise<void> {
  if (!isTauri()) return;
  const [saved, recent] = await Promise.all([
    invoke<RecentFolder[]>("saved_folders"),
    invoke<RecentFolder[]>("recent_folders"),
  ]);
  lists.saved = saved;
  lists.recent = recent.filter((r) => !saved.some((s) => s.path === r.path));
}

/**
 * A folder opened from outside the tree (menu, dialog, recent, Finder,
 * drop): shown expanded and read afresh. `select` names a photo in it.
 */
export function openRoot(path: string, select: string | null = null): Promise<void> {
  tree.children.delete(path);
  refreshStats(path);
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

/**
 * Folders the Finder changed (#11): read their subfolders again if they
 * were read, and count them again if they were counted.
 */
export async function refreshTree(dirs: readonly string[]): Promise<void> {
  for (const dir of dirs) {
    if (tree.stats.has(dir)) refreshStats(dir);
    if (!Array.isArray(tree.children.get(dir)) || !isTauri()) continue;
    try {
      const list = await invoke<Subfolder[]>("list_subfolders", { path: dir });
      tree.children.set(dir, sortByName(list));
    } catch (reason) {
      tree.children.set(dir, reason as FailReason);
    }
  }
}

export function collapse(path: string): void {
  tree.expanded.delete(path);
}

/** Counts a folder again, after a photo left it or came back (#36). */
export function refreshStats(path: string): void {
  requested.delete(path);
  requestStats([path]);
}

/** Asks Rust for the counts of folders not yet known, in one call. */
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
