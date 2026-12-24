import { describe, expect, it } from "vitest";
import { TRIM_MIN, arrowStep, canTrim, isWhole, moveHandle, preciseClock, wholeVideo } from "./trim";

describe("trim", () => {
  it("only offers trimming for videos longer than the shortest copy", () => {
    expect(canTrim(10)).toBe(true);
    expect(canTrim(TRIM_MIN)).toBe(false);
    expect(canTrim(NaN)).toBe(false);
    expect(canTrim(Infinity)).toBe(false);
  });

  it("keeps the handles inside the video", () => {
    const range = wholeVideo(10);
    expect(moveHandle(range, "start", -3, 10)).toEqual({ start: 0, end: 10 });
    expect(moveHandle(range, "end", 12, 10)).toEqual({ start: 0, end: 10 });
    expect(moveHandle(range, "start", 2.5, 10)).toEqual({ start: 2.5, end: 10 });
  });

  it("keeps the shortest length between the handles", () => {
    const range = { start: 2, end: 6 };
    expect(moveHandle(range, "start", 5.8, 10)).toEqual({ start: 5, end: 6 });
    expect(moveHandle(range, "end", 2.2, 10)).toEqual({ start: 2, end: 3 });
    expect(moveHandle(range, "end", NaN, 10)).toEqual(range);
  });

  it("knows when nothing would be cut", () => {
    expect(isWhole(wholeVideo(10), 10)).toBe(true);
    expect(isWhole({ start: 0, end: 9 }, 10)).toBe(false);
  });

  it("steps and shows tenths", () => {
    expect(arrowStep(false)).toBe(0.1);
    expect(arrowStep(true)).toBe(1);
    expect(preciseClock(65.34)).toBe("1:05.3");
    expect(preciseClock(59.96)).toBe("1:00.0");
    expect(preciseClock(3725)).toBe("1:02:05.0");
    expect(preciseClock(NaN)).toBe("0:00.0");
  });
});
