// Dragging photos (#71–#76): one state for the grid, the tray and the
// single view. Inside the window it is pointer events, not HTML drag and
// drop: Tauri takes that for files from outside. Drop targets mark
// themselves with data attributes (data-drop-folder, data-drop-album,
// data-drop-tray); this module finds them under the pointer.
//
// When the pointer leaves the window, the drag is handed to macOS with the
// files (src-tauri/src/drag.rs), so they can go to the Finder, a mail or an
// upload field (#72). Back over the window, Tauri reports them as dropped
// files; `nativeOver` and `nativeDrop` turn that into the same targets.

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { t } from "$lib/i18n/index.svelte";

export type DropTarget =
  | { kind: "folder"; path: string; name: string }
  | { kind: "album"; id: string; name: string }
  | { kind: "tray" };

export interface DragSource {
  /** Absolute paths of the photos dragged. */
  paths: string[];
  /** What the label at the pointer says over no target: a name or "3 photos". */
  title: string;
  /** The photos may be moved: their folder is writable. */
  movable: boolean;
  /** Dropped on a target inside the window; `copy` with ⌥ held. */
  ondrop: (target: DropTarget, copy: boolean) => void;
}

export const drag = $state({
  source: null as DragSource | null,
  /** The pointer, in CSS pixels of the window. */
  x: 0,
  y: 0,
  target: null as DropTarget | null,
  /** ⌥ is held: a folder gets a copy (#74). */
  copy: false,
  /** Files from outside (the Finder) are over the window. */
  external: false,
  /** Our own photos are dragged as files by macOS (#72). */
  native: null as DragSource | null,
});

/** Something is being dragged over the window, from inside or outside. */
export function dragging(): boolean {
  return drag.source !== null || drag.external || drag.native !== null;
}

const SELECTOR = "[data-drop-folder], [data-drop-tray], [data-drop-album]";

/** The drop target an element belongs to. */
export function targetOf(element: Element | null): { element: HTMLElement; target: DropTarget } | null {
  const found = element?.closest<HTMLElement>(SELECTOR);
  if (!found) return null;
  const { dropFolder, dropAlbum, dropLabel } = found.dataset;
  if (dropFolder) {
    const name = dropLabel || dropFolder.slice(dropFolder.lastIndexOf("/") + 1) || dropFolder;
    return { element: found, target: { kind: "folder", path: dropFolder, name } };
  }
  if (dropAlbum) return { element: found, target: { kind: "album", id: dropAlbum, name: dropLabel ?? "" } };
  return { element: found, target: { kind: "tray" } };
}

/** May the dragged photos go onto this target? A folder needs them movable or ⌥. */
export function accepts(target: DropTarget | null, movable: boolean, copy: boolean): boolean {
  if (!target) return false;
  return target.kind !== "folder" || movable || copy;
}

/** What the label at the pointer says (#74): what a drop here does. */
export function labelFor(title: string, target: DropTarget | null, copy: boolean): string {
  if (!target) return title;
  if (target.kind === "tray") return t("drag.toTray");
  if (target.kind === "album") return t("drag.toAlbum", { album: target.name });
  return t(copy ? "drag.copyTo" : "drag.moveTo", { folder: target.name });
}

let marked: HTMLElement | null = null;
let lastExternal = false;
let scrollFrame = 0;

/** Near the top or bottom edge of a `[data-drag-scroll]` area (the
 * sidebar), it scrolls while something is dragged (#76). */
function autoScroll() {
  scrollFrame = 0;
  if (!dragging()) return;
  const EDGE = 32;
  const SPEED = 10;
  let moved = false;
  for (const area of document.querySelectorAll<HTMLElement>("[data-drag-scroll]")) {
    const r = area.getBoundingClientRect();
    if (drag.x < r.left || drag.x > r.right || drag.y < r.top || drag.y > r.bottom) continue;
    const before = area.scrollTop;
    if (drag.y < r.top + EDGE) area.scrollTop -= SPEED;
    else if (drag.y > r.bottom - EDGE) area.scrollTop += SPEED;
    moved ||= area.scrollTop !== before;
  }
  // Something else is under the pointer now.
  if (moved) hover(drag.x, drag.y, lastExternal);
  else scrollFrame = requestAnimationFrame(autoScroll);
}

/** Finds the target under the pointer and marks it with `.drop-target`.
 * `external`: files from outside, which only the tray and albums take (#75). */
export function hover(x: number, y: number, external = false): DropTarget | null {
  drag.x = x;
  drag.y = y;
  const movable = (drag.source ?? drag.native)?.movable ?? true;
  const hit = targetOf(document.elementFromPoint(x, y));
  const fits = hit && (external ? hit.target.kind !== "folder" : accepts(hit.target, movable, drag.copy));
  const ok = fits ? hit : null;
  lastExternal = external;
  if (!scrollFrame) scrollFrame = requestAnimationFrame(autoScroll);
  if (ok?.element !== marked) {
    marked?.classList.remove("drop-target");
    ok?.element.classList.add("drop-target");
    marked = ok?.element ?? null;
  }
  drag.target = ok?.target ?? null;
  return drag.target;
}

/** No target marked any more. */
export function unmark() {
  marked?.classList.remove("drop-target");
  marked = null;
  drag.target = null;
}

/** Ends a drag inside the window: no target marked, nothing dragged. */
export function clearDrag() {
  unmark();
  drag.source = null;
  drag.target = null;
  drag.copy = false;
}

/** The click after a drag ends belongs to the drag, not to what is under it. */
function swallowClick() {
  const stop = (event: MouseEvent) => {
    event.stopPropagation();
    event.preventDefault();
  };
  window.addEventListener("click", stop, { capture: true, once: true });
  setTimeout(() => window.removeEventListener("click", stop, { capture: true }), 0);
}

/** Pixels the pointer must travel before a press becomes a drag. */
export const DRAG_AFTER_PX = 6;

/**
 * A press that may become a drag. `begin` is asked once the pointer has
 * moved far enough and says what is dragged (null: nothing). Call from a
 * pointerdown handler.
 */
export function pressToDrag(event: PointerEvent, element: HTMLElement, begin: () => DragSource | null): void {
  if (event.button !== 0 || drag.source) return;
  const id = event.pointerId;
  const start = { x: event.clientX, y: event.clientY };
  let started = false;
  let prepared: Promise<number> | null = null;

  const onmove = (e: PointerEvent) => {
    if (e.pointerId !== id) return;
    if (!started) {
      if (Math.hypot(e.clientX - start.x, e.clientY - start.y) < DRAG_AFTER_PX) return;
      const source = begin();
      if (!source || source.paths.length === 0) return stop();
      started = true;
      drag.source = source;
      drag.copy = e.altKey;
      // Edited versions take a moment to render: start now, while the
      // pointer is still on its way out.
      if (isTauri()) prepared = invoke<number>("prepare_native_drag", { paths: source.paths });
      try {
        element.setPointerCapture(id);
      } catch {
        // The pointer is gone already; pointerup ends the drag.
      }
    }
    drag.copy = e.altKey;
    if (prepared && outside(e.clientX, e.clientY)) return handOff(prepared);
    hover(e.clientX, e.clientY);
  };

  const handOff = (id: Promise<number>) => {
    const source = drag.source;
    swallowClick();
    stop();
    drag.native = source;
    void id
      .then((n) => invoke<boolean>("start_native_drag", { id: n }))
      .then((running) => {
        if (!running) drag.native = null;
      })
      .catch(() => (drag.native = null));
  };

  const finish = (drop: boolean) => {
    const { source, target, copy } = drag;
    if (started && source) {
      swallowClick();
      if (drop && target && accepts(target, source.movable, copy)) source.ondrop(target, copy);
    }
    stop();
  };

  const onup = (e: PointerEvent) => e.pointerId === id && finish(true);
  const oncancel = (e: PointerEvent) => e.pointerId === id && finish(false);
  const onkey = (e: KeyboardEvent) => {
    if (!started) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      finish(false);
    } else if (e.key === "Alt") {
      drag.copy = e.type === "keydown";
      hover(drag.x, drag.y);
    }
  };

  function stop() {
    window.removeEventListener("pointermove", onmove, true);
    window.removeEventListener("pointerup", onup, true);
    window.removeEventListener("pointercancel", oncancel, true);
    window.removeEventListener("keydown", onkey, true);
    window.removeEventListener("keyup", onkey, true);
    if (element.hasPointerCapture?.(id)) element.releasePointerCapture(id);
    if (started) clearDrag();
    started = false;
  }

  window.addEventListener("pointermove", onmove, true);
  window.addEventListener("pointerup", onup, true);
  window.addEventListener("pointercancel", oncancel, true);
  window.addEventListener("keydown", onkey, true);
  window.addEventListener("keyup", onkey, true);
}

/** The pointer is at the edge of the window or beyond. */
function outside(x: number, y: number): boolean {
  const EDGE = 2;
  return x < EDGE || y < EDGE || x > window.innerWidth - EDGE || y > window.innerHeight - EDGE;
}

/** Tauri reports positions in physical pixels. */
function cssPoint(position: { x: number; y: number }): { x: number; y: number } {
  const scale = window.devicePixelRatio || 1;
  return { x: position.x / scale, y: position.y / scale };
}

/** Our own photos, dragged by macOS, are over the window again. */
export function nativeOver(position: { x: number; y: number }): void {
  const { x, y } = cssPoint(position);
  hover(x, y);
}

/** Files from outside over the window (#75): the tray or album under them. */
export function externalOver(position: { x: number; y: number }): DropTarget | null {
  const { x, y } = cssPoint(position);
  return hover(x, y, true);
}

/** Our own photos were dropped back into the window: the same targets as inside. */
export function nativeDrop(position: { x: number; y: number }): void {
  const source = drag.native;
  const { x, y } = cssPoint(position);
  const target = hover(x, y);
  unmark();
  if (source && accepts(target, source.movable, false) && target) source.ondrop(target, false);
}

/** Listens for the end of macOS drags; returns the unlisten function. */
export function listenNativeDrag(): Promise<UnlistenFn> {
  return listen<boolean>("drag://ended", () => {
    // The drop on our own window comes first; let it be handled.
    setTimeout(() => {
      unmark();
      drag.native = null;
    }, 0);
  });
}
