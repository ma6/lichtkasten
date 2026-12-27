// Live and Motion Photos (#86): where the motion of a photo plays from.
import { convertFileSrc } from "@tauri-apps/api/core";

interface Moving {
  /** The video next to the photo (Live Photo), a name in the same folder. */
  live?: string;
  /** A video inside the JPEG (Motion Photo). */
  motion?: boolean;
}

/** Whether choosing a photo in the grid plays its motion (#121). `hovered`:
 * the pointer resting on it has started it already, so a click does not again. */
export function playsOnSelect(entry: Moving, how: { reduced: boolean; hovered: boolean }): boolean {
  return !!(entry.live || entry.motion) && !how.reduced && !how.hovered;
}

/** The lk-video URL of the motion of the photo at `file`, if it has one. */
export function motionSrc(file: string, entry: Moving): string | undefined {
  if (entry.live) return convertFileSrc(`${file.slice(0, file.lastIndexOf("/") + 1)}${entry.live}`, "lk-video");
  return entry.motion ? `${convertFileSrc(file, "lk-video")}?motion=1` : undefined;
}
