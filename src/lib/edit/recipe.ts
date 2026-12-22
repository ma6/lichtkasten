// The edit recipe (#20–#23) as the frontend handles it. Rust owns the
// format and the rendering (src-tauri/src/edit/); this file mirrors the
// values, the geometry for the crop and red-eye tools, and the steps of
// the edit view. Pure, so it can be tested without Tauri.

export interface Crop {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Eye {
  x: number;
  y: number;
  r: number;
}

/** What the edit view changes; field names as in Rust's Recipe. */
export interface Recipe {
  /** Quarter turns clockwise: 0, 90, 180 or 270. */
  rotate: number;
  /** Degrees, -45 to 45, clockwise positive. */
  straighten: number;
  /** In the frame (turned and straightened photo), top left origin; null: all. */
  crop: Crop | null;
  auto: boolean;
  exposure: number;
  highlights: number;
  shadows: number;
  contrast: number;
  saturation: number;
  warmth: number;
  mono: boolean;
  sepia: number;
  sharpen: number;
  redEyeAuto: boolean;
  /** Normalised to the upright original, the radius to its long edge. */
  redEyes: Eye[];
}

export const ORIGINAL: Readonly<Recipe> = Object.freeze({
  rotate: 0,
  straighten: 0,
  crop: null,
  auto: false,
  exposure: 0,
  highlights: 0,
  shadows: 0,
  contrast: 0,
  saturation: 0,
  warmth: 0,
  mono: false,
  sepia: 0,
  sharpen: 0,
  redEyeAuto: false,
  redEyes: [],
});

/** A recipe from Rust (defaults left out) with every field filled. */
export function complete(partial: Partial<Recipe> | null | undefined): Recipe {
  return { ...ORIGINAL, redEyes: [], ...(partial ?? {}) };
}

export function isOriginal(recipe: Recipe): boolean {
  return sameRecipe(recipe, ORIGINAL);
}

export function sameRecipe(a: Recipe, b: Recipe): boolean {
  return JSON.stringify(complete(a)) === JSON.stringify(complete(b));
}

/** The recipe after quarter turns clockwise (negative: anticlockwise); the crop turns along (as in Rust). */
export function rotated(recipe: Recipe, quarters: number): Recipe {
  const steps = ((quarters % 4) + 4) % 4;
  let crop = recipe.crop;
  for (let i = 0; i < steps; i++) {
    if (crop) crop = { x: 1 - crop.y - crop.h, y: crop.x, w: crop.h, h: crop.w };
  }
  return { ...recipe, crop, rotate: (recipe.rotate + 90 * steps) % 360 };
}

/** The zoom that lets a picture of w×h turned by `degrees` cover a frame of the same size (as in Rust). */
export function coverScale(w: number, h: number, degrees: number): number {
  const a = (Math.abs(degrees) * Math.PI) / 180;
  const sin = Math.sin(a);
  const cos = Math.cos(a);
  return Math.max(cos + (h / w) * sin, cos + (w / h) * sin);
}

export interface Point {
  x: number;
  y: number;
}

/**
 * A point of the upright original (0 to 1) where it shows in the result
 * (0 to 1 of the cropped picture). `frame` is the aspect (width / height)
 * of the turned photo.
 */
export function toResult(p: Point, recipe: Recipe, frame: number): Point {
  let { x, y } = turn(p, recipe.rotate);
  // Straighten about the centre, in pixels of a frame frame × 1.
  const s = coverScale(frame, 1, recipe.straighten);
  const a = (recipe.straighten * Math.PI) / 180;
  const dx = (x - 0.5) * frame;
  const dy = y - 0.5;
  x = 0.5 + (s * (dx * Math.cos(a) - dy * Math.sin(a))) / frame;
  y = 0.5 + s * (dx * Math.sin(a) + dy * Math.cos(a));
  const c = recipe.crop ?? { x: 0, y: 0, w: 1, h: 1 };
  return { x: (x - c.x) / c.w, y: (y - c.y) / c.h };
}

/** The other way round: a point of the result back on the upright original. */
export function toOriginal(p: Point, recipe: Recipe, frame: number): Point {
  const c = recipe.crop ?? { x: 0, y: 0, w: 1, h: 1 };
  const fx = c.x + p.x * c.w;
  const fy = c.y + p.y * c.h;
  const s = coverScale(frame, 1, recipe.straighten);
  const a = (recipe.straighten * Math.PI) / 180;
  const dx = ((fx - 0.5) * frame) / s;
  const dy = (fy - 0.5) / s;
  const x = 0.5 + (dx * Math.cos(a) + dy * Math.sin(a)) / frame;
  const y = 0.5 + (-dx * Math.sin(a) + dy * Math.cos(a));
  return turn({ x, y }, (360 - recipe.rotate) % 360);
}

/** A normalised point after quarter turns clockwise. */
function turn(p: Point, degrees: number): Point {
  switch (degrees) {
    case 90:
      return { x: 1 - p.y, y: p.x };
    case 180:
      return { x: 1 - p.x, y: 1 - p.y };
    case 270:
      return { x: p.y, y: 1 - p.x };
    default:
      return { ...p };
  }
}

// --- Crop -------------------------------------------------------------

export type AspectChoice =
  | "free"
  | "original"
  | "1:1"
  | "4:3"
  | "3:2"
  | "16:9"
  | "4:5"
  | "1.91:1"
  | "9:16"
  | "2.39:1";

/** The crop formats as the edit view groups them (#41). */
export const ASPECT_GROUPS: { group: "general" | "social" | "film"; choices: AspectChoice[] }[] = [
  { group: "general", choices: ["free", "original", "1:1", "4:3", "3:2", "16:9"] },
  { group: "social", choices: ["4:5", "1.91:1", "9:16"] },
  { group: "film", choices: ["2.39:1"] },
];

/** Formats made for one orientation (posts, stories, cinema): "Landscape/Portrait" does not turn them. */
export function fixedOrientation(choice: AspectChoice): "portrait" | "landscape" | null {
  if (choice === "4:5" || choice === "9:16") return "portrait";
  if (choice === "1.91:1" || choice === "2.39:1") return "landscape";
  return null;
}

/** Whether "Landscape/Portrait" applies to the format. */
export function turnable(choice: AspectChoice): boolean {
  return choice !== "free" && choice !== "1:1" && fixedOrientation(choice) === null;
}

/**
 * The crop's width / height in normalised units of a frame with aspect
 * `frame`, or null for free. `portrait` puts the long side upright.
 */
export function aspectOf(choice: AspectChoice, frame: number, portrait: boolean): number | null {
  if (choice === "free") return null;
  let ratio: number;
  if (choice === "original") ratio = frame >= 1 ? frame : 1 / frame;
  else {
    const [a, b] = choice.split(":").map(Number);
    ratio = a / b;
  }
  if (fixedOrientation(choice) === null && portrait) ratio = 1 / ratio;
  return ratio / frame;
}

const MIN = 0.05;

/** The largest crop of `aspect` (normalised) about the centre of `crop`, inside the frame. */
export function fitAspect(crop: Crop, aspect: number | null): Crop {
  if (aspect === null) return crop;
  const cx = crop.x + crop.w / 2;
  const cy = crop.y + crop.h / 2;
  let w = Math.min(1, aspect);
  let h = w / aspect;
  if (h > 1) {
    h = 1;
    w = aspect;
  }
  // As large as it fits around the old centre, but no larger than before.
  const room = Math.min(1, (2 * Math.min(cx, 1 - cx)) / w, (2 * Math.min(cy, 1 - cy)) / h);
  const keep = Math.max(Math.min(crop.w / w, crop.h / h), room);
  const k = Math.min(1, keep);
  w *= k;
  h *= k;
  return clampCrop({ x: cx - w / 2, y: cy - h / 2, w, h });
}

/** Moves a crop back inside the frame. */
function clampCrop(c: Crop): Crop {
  const w = Math.min(1, Math.max(MIN, c.w));
  const h = Math.min(1, Math.max(MIN, c.h));
  return { x: Math.min(1 - w, Math.max(0, c.x)), y: Math.min(1 - h, Math.max(0, c.y)), w, h };
}

/** Where a drag started: inside the box, or one of its edges or corners. */
export type Handle = "move" | "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";

/** The crop after dragging `handle` by dx, dy (normalised to the frame), keeping `aspect` if set. */
export function dragCrop(start: Crop, handle: Handle, dx: number, dy: number, aspect: number | null): Crop {
  if (handle === "move") return clampCrop({ ...start, x: start.x + dx, y: start.y + dy });
  // The side opposite the handle stays; an edge handle keeps the box centred across.
  const sx = handle.includes("w") ? -1 : handle.includes("e") ? 1 : 0;
  const sy = handle.includes("n") ? -1 : handle.includes("s") ? 1 : 0;
  const ax = sx < 0 ? start.x + start.w : sx > 0 ? start.x : start.x + start.w / 2;
  const ay = sy < 0 ? start.y + start.h : sy > 0 ? start.y : start.y + start.h / 2;
  let w = sx ? Math.max(MIN, start.w + sx * dx) : null;
  let h = sy ? Math.max(MIN, start.h + sy * dy) : null;
  if (aspect !== null) {
    if (w === null) w = (h as number) * aspect;
    else if (h === null) h = w / aspect;
    else if (h * aspect > w) w = h * aspect;
    else h = w / aspect;
  }
  w ??= start.w;
  h ??= start.h;
  const room = (s: number, a: number) => (s < 0 ? a : s > 0 ? 1 - a : 2 * Math.min(a, 1 - a));
  const maxW = room(sx, ax);
  const maxH = room(sy, ay);
  if (aspect !== null) {
    const k = Math.min(1, maxW / w, maxH / h);
    w *= k;
    h *= k;
  } else {
    w = Math.min(w, maxW);
    h = Math.min(h, maxH);
  }
  const x = sx < 0 ? ax - w : sx > 0 ? ax : ax - w / 2;
  const y = sy < 0 ? ay - h : sy > 0 ? ay : ay - h / 2;
  return { x, y, w, h };
}

// --- Steps in the edit view --------------------------------------------

/** ⌘Z and ⇧⌘Z inside the edit view: every finished change is a step. */
export class Steps {
  private list: Recipe[];
  private at = 0;

  constructor(first: Recipe) {
    this.list = [first];
  }

  get current(): Recipe {
    return this.list[this.at];
  }

  get canUndo(): boolean {
    return this.at > 0;
  }

  get canRedo(): boolean {
    return this.at < this.list.length - 1;
  }

  /** A finished change; a change to what is already there is no step. */
  push(next: Recipe): void {
    if (sameRecipe(next, this.current)) return;
    this.list = [...this.list.slice(0, this.at + 1), next];
    this.at = this.list.length - 1;
  }

  undo(): Recipe {
    if (this.at > 0) this.at--;
    return this.current;
  }

  redo(): Recipe {
    if (this.at < this.list.length - 1) this.at++;
    return this.current;
  }
}
