// Native context menus (#38). The webview's own menu (Open Image in New
// Window, Look Up, Inspect Element …) never shows: +layout.svelte stops it
// everywhere, and whatever has a menu opens its own through `popup`.

import { isTauri } from "@tauri-apps/api/core";
import { LogicalPosition } from "@tauri-apps/api/dpi";
import { Menu } from "@tauri-apps/api/menu";
import { t } from "$lib/i18n/index.svelte";
import type {
  CheckMenuItemOptions,
  MenuItemOptions,
  PredefinedMenuItemOptions,
  SubmenuOptions,
} from "@tauri-apps/api/menu";

export type MenuEntry = MenuItemOptions | CheckMenuItemOptions | SubmenuOptions | PredefinedMenuItemOptions;

/** What the single view tells the page when its menu opens. */
export interface ViewMenu {
  anchor?: LogicalPosition;
  /** A photo that zooms (not a video). */
  zoomable: boolean;
  /** Shown whole, so "Zoom to Fit" has nothing to do. */
  fitted: boolean;
}

/** What the grid tells the page: a menu for the chosen photos or the empty area. */
export interface GridMenu {
  anchor?: LogicalPosition;
  on: "photos" | "empty";
}

export const SEPARATOR: PredefinedMenuItemOptions = { item: "Separator" };

/** ⇧F10 or the context-menu key: the keyboard's right-click. */
export function isMenuKey(event: KeyboardEvent): boolean {
  return event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey);
}

/**
 * Where a menu opens: at the pointer for a right-click, below the left edge
 * of `element` for the keyboard (and for a click without coordinates).
 */
export function anchorOf(event: MouseEvent | KeyboardEvent | undefined, element?: Element | null): LogicalPosition | undefined {
  if (event instanceof MouseEvent && (event.clientX !== 0 || event.clientY !== 0)) {
    return new LogicalPosition(event.clientX, event.clientY);
  }
  if (!element) return undefined;
  const rect = element.getBoundingClientRect();
  return new LogicalPosition(rect.left + Math.min(16, rect.width / 2), rect.top + Math.min(rect.height, 24));
}

/** Drops separators at the ends and doubled ones, left by optional entries. */
export function tidy(entries: MenuEntry[]): MenuEntry[] {
  const isSeparator = (e: MenuEntry) => "item" in e && e.item === "Separator";
  const out: MenuEntry[] = [];
  for (const entry of entries) {
    if (isSeparator(entry) && (out.length === 0 || isSeparator(out[out.length - 1]))) continue;
    out.push(entry);
  }
  while (out.length > 0 && isSeparator(out[out.length - 1])) out.pop();
  return out;
}

export async function popup(entries: MenuEntry[], at?: LogicalPosition): Promise<void> {
  if (!isTauri()) return;
  const menu = await Menu.new({ items: tidy(entries) });
  await menu.popup(at);
}

/** Cut, Copy, Paste and Select All for text fields, nothing else. */
export function textFieldMenu(at?: LogicalPosition): Promise<void> {
  return popup(
    [
      { item: "Cut", text: t("menu.cut") },
      { item: "Copy", text: t("menu.copy") },
      { item: "Paste", text: t("menu.paste") },
      SEPARATOR,
      { item: "SelectAll", text: t("menu.selectAll") },
    ],
    at,
  );
}

/** Whether a right-click on `target` should get the text-field menu. */
export function isTextField(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  if (target instanceof HTMLTextAreaElement) return !target.disabled;
  if (target instanceof HTMLInputElement) {
    const textual = ["text", "search", "url", "email", "tel", "password", "number", ""];
    return textual.includes(target.type) && !target.disabled;
  }
  return false;
}
