// Dragging photos (#71–#76): one state for the grid, the tray and the
// single view. Inside the window it is pointer events, not HTML drag and
// drop: Tauri takes that for files from outside. Drop targets mark
// themselves with data attributes (data-drop-folder, data-drop-album,
// data-drop-tray); this module finds them under the pointer.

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
});

/** Something is being dragged over the window, from inside or outside. */
export function dragging(): boolean {
  return drag.source !== null || drag.external;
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

let marked: HTMLElement | null = null;

/** Finds the target under the pointer and marks it with `.drop-target`. */
export function hover(x: number, y: number, movable = drag.source?.movable ?? true): DropTarget | null {
  drag.x = x;
  drag.y = y;
  const hit = targetOf(document.elementFromPoint(x, y));
  const ok = hit && accepts(hit.target, movable, drag.copy) ? hit : null;
  if (ok?.element !== marked) {
    marked?.classList.remove("drop-target");
    ok?.element.classList.add("drop-target");
    marked = ok?.element ?? null;
  }
  drag.target = ok?.target ?? null;
  return drag.target;
}

/** Ends any drag: no target marked, nothing dragged. */
export function clearDrag() {
  marked?.classList.remove("drop-target");
  marked = null;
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

  const onmove = (e: PointerEvent) => {
    if (e.pointerId !== id) return;
    if (!started) {
      if (Math.hypot(e.clientX - start.x, e.clientY - start.y) < DRAG_AFTER_PX) return;
      const source = begin();
      if (!source || source.paths.length === 0) return stop();
      started = true;
      drag.source = source;
      drag.copy = e.altKey;
      try {
        element.setPointerCapture(id);
      } catch {
        // The pointer is gone already; pointerup ends the drag.
      }
    }
    drag.copy = e.altKey;
    hover(e.clientX, e.clientY);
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
