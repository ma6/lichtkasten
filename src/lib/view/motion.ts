// Live and Motion Photos (#86): where the motion of a photo plays from.
import { convertFileSrc } from "@tauri-apps/api/core";

interface Moving {
  /** The video next to the photo (Live Photo), a name in the same folder. */
  live?: string;
  /** A video inside the JPEG (Motion Photo). */
  motion?: boolean;
}

/** The lk-video URL of the motion of the photo at `file`, if it has one. */
export function motionSrc(file: string, entry: Moving): string | undefined {
  if (entry.live) return convertFileSrc(`${file.slice(0, file.lastIndexOf("/") + 1)}${entry.live}`, "lk-video");
  return entry.motion ? `${convertFileSrc(file, "lk-video")}?motion=1` : undefined;
}

/** "Reduce motion" in the system settings: nothing moves by itself. */
export function motionReduced(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}
