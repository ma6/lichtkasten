// "Trim" for videos (#81): the two handles of the trim bar. Pure, so the
// rules are tested apart from the view.

/** The shortest copy, in seconds. */
export const TRIM_MIN = 1;

export interface TrimRange {
  start: number;
  end: number;
}

/** A video can be trimmed if it is longer than the shortest copy. */
export function canTrim(duration: number): boolean {
  return Number.isFinite(duration) && duration > TRIM_MIN;
}

/** The whole video, where the bar starts. */
export function wholeVideo(duration: number): TrimRange {
  return { start: 0, end: Math.max(0, duration) };
}

/**
 * Moves one handle to `to` seconds. It stays inside the video and at least
 * TRIM_MIN from the other handle, which does not move.
 */
export function moveHandle(range: TrimRange, handle: "start" | "end", to: number, duration: number): TrimRange {
  const value = Number.isFinite(to) ? to : handle === "start" ? range.start : range.end;
  if (handle === "start") return { start: Math.min(Math.max(0, value), Math.max(0, range.end - TRIM_MIN)), end: range.end };
  return { start: range.start, end: Math.max(Math.min(duration, value), Math.min(duration, range.start + TRIM_MIN)) };
}

/** Seconds one arrow key moves a handle: a tenth, with ⇧ a whole second. */
export function arrowStep(shift: boolean): number {
  return shift ? 1 : 0.1;
}

/** Whether the range is all of the video, so a copy would change nothing. */
export function isWhole(range: TrimRange, duration: number): boolean {
  return range.start <= 0.05 && range.end >= duration - 0.05;
}

/** "1:05.3": minutes, seconds and tenths, for the handles. */
export function preciseClock(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "0:00.0";
  const tenths = Math.round(seconds * 10);
  const whole = Math.floor(tenths / 10);
  const m = Math.floor(whole / 60);
  const h = Math.floor(m / 60);
  const ss = `${String(whole % 60).padStart(2, "0")}.${tenths % 10}`;
  return h > 0 ? `${h}:${String(m % 60).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}
