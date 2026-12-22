import { describe, expect, it } from "vitest";
import { SEPARATOR, isMenuKey, tidy, type MenuEntry } from "./contextmenu";

const key = (k: string, shiftKey = false) => ({ key: k, shiftKey }) as KeyboardEvent;

describe("context menus", () => {
  it("⇧F10 and the context-menu key open a menu", () => {
    expect(isMenuKey(key("ContextMenu"))).toBe(true);
    expect(isMenuKey(key("F10", true))).toBe(true);
    expect(isMenuKey(key("F10"))).toBe(false);
    expect(isMenuKey(key("Enter", true))).toBe(false);
  });

  it("leaves no separator at the ends or twice in a row", () => {
    const a: MenuEntry = { text: "a" };
    const b: MenuEntry = { text: "b" };
    expect(tidy([SEPARATOR, a, SEPARATOR, SEPARATOR, b, SEPARATOR])).toEqual([a, SEPARATOR, b]);
    expect(tidy([SEPARATOR])).toEqual([]);
  });
});
