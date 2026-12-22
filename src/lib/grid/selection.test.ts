import { describe, expect, it } from "vitest";
import { EMPTY, afterRemoval, all, chosenInOrder, click, forMenu, moveTo, only, type Selection } from "./selection";

const names = ["a", "b", "c", "d", "e"];
const chosen = (s: Selection) => chosenInOrder(s, names);

describe("selection", () => {
  it("a click selects one photo", () => {
    const s = click(all(EMPTY, names), names, 2);
    expect(chosen(s)).toEqual(["c"]);
    expect(s.selected).toBe("c");
    expect(s.anchor).toBe("c");
  });

  it("⌘-click adds and removes", () => {
    let s = click(only("a"), names, 2, { toggle: true });
    expect(chosen(s)).toEqual(["a", "c"]);
    expect(s.selected).toBe("c");
    s = click(s, names, 2, { toggle: true });
    expect(chosen(s)).toEqual(["a"]);
    expect(s.selected).toBe("a");
    s = click(s, names, 0, { toggle: true });
    expect(s).toEqual({ selected: null, chosen: new Set(), anchor: null });
  });

  it("removing the current photo with ⌘ hands over to the next chosen one", () => {
    const s = click(click(click(only("a"), names, 2, { toggle: true }), names, 4, { toggle: true }), names, 2, {
      toggle: true,
    });
    expect(chosen(s)).toEqual(["a", "e"]);
    // c was not current (e was), so e stays current.
    expect(s.selected).toBe("e");
    const t = click(click(only("a"), names, 2, { toggle: true }), names, 2, { toggle: true });
    expect(t.selected).toBe("a");
  });

  it("⇧-click selects the range from the anchor, in both directions", () => {
    const s = click(only("b"), names, 3, { extend: true });
    expect(chosen(s)).toEqual(["b", "c", "d"]);
    expect(s.selected).toBe("d");
    expect(s.anchor).toBe("b");
    expect(chosen(click(s, names, 0, { extend: true }))).toEqual(["a", "b"]);
  });

  it("⌘⇧-click adds a range to what is chosen", () => {
    const s = click(click(only("a"), names, 3, { toggle: true }), names, 4, { toggle: true, extend: true });
    expect(chosen(s)).toEqual(["a", "d", "e"]);
  });

  it("⇧-click without an anchor selects just that photo", () => {
    expect(chosen(click(EMPTY, names, 2, { extend: true }))).toEqual(["c"]);
  });

  it("arrow keys move, ⇧ drags the range along", () => {
    expect(chosen(moveTo(only("b"), names, 2, false))).toEqual(["c"]);
    let s = moveTo(only("b"), names, 2, true);
    s = moveTo(s, names, 3, true);
    expect(chosen(s)).toEqual(["b", "c", "d"]);
    s = moveTo(s, names, 0, true);
    expect(chosen(s)).toEqual(["a", "b"]);
  });

  it("⌘A selects all and keeps the current photo", () => {
    const s = all(only("c"), names);
    expect(chosen(s)).toEqual(names);
    expect(s.selected).toBe("c");
    expect(all(EMPTY, names).selected).toBe("a");
    expect(all(EMPTY, [])).toBe(EMPTY);
  });

  it("after removal, the photo after the last removed one is selected", () => {
    const s = click(only("b"), names, 2, { extend: true });
    expect(afterRemoval(s, names, ["a", "d", "e"])).toEqual(only("d"));
    expect(afterRemoval(only("e"), names, ["a", "b", "c", "d"])).toEqual(only("d"));
    expect(afterRemoval(only("a"), ["a"], [])).toEqual(EMPTY);
  });

  it("after removal, what is still chosen stays selected", () => {
    const s = click(only("b"), names, 3, { extend: true });
    const t = afterRemoval(s, names, ["a", "b", "e"]);
    expect(chosenInOrder(t, names)).toEqual(["b"]);
    expect(t.selected).toBe("b");
  });

  it("a right-click inside the selection keeps it", () => {
    const s = forMenu(click(only("a"), names, 2, { extend: true }), "b");
    expect(chosen(s)).toEqual(["a", "b", "c"]);
    expect(s.selected).toBe("b");
  });

  it("a right-click outside the selection selects only that photo", () => {
    const s = forMenu(only("a"), "d");
    expect(chosen(s)).toEqual(["d"]);
    expect(s.selected).toBe("d");
  });
});
