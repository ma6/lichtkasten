// Sorting in (#59, #60): photos and videos from a folder are copied into a
// target by date; see src-tauri/src/intake/mod.rs. The settings live in the
// app's store (state.json), read and written by Rust.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { t } from "$lib/i18n/index.svelte";

export const INTAKE_SETTINGS_EVENT = "intake://settings";
export const INTAKE_PROGRESS_EVENT = "intake://progress";
export const INTAKE_DONE_EVENT = "intake://done";

export type IntakeFolders = "ym" | "ymd" | "y" | "flat";
export const INTAKE_FOLDERS: readonly IntakeFolders[] = ["ym", "ymd", "y", "flat"];

export type IntakeNaming = "date" | "original";
export const INTAKE_NAMINGS: readonly IntakeNaming[] = ["date", "original"];

export interface IntakeSettings {
  photoTarget: string | null;
  /** Videos in a folder of their own; null puts them with the photos. */
  videoTarget: string | null;
  folders: IntakeFolders;
  naming: IntakeNaming;
  /** Off unless chosen: originals stay where they were. */
  trashOriginals: boolean;
  watched: string[];
  watching: boolean;
  /** Go on with the window closed (#119, macOS). */
  background: boolean;
  /** ⌘Q goes on in the background without asking (#125). */
  quitKeeps: boolean;
}

export const DEFAULT_INTAKE: IntakeSettings = {
  photoTarget: null,
  videoTarget: null,
  folders: "ym",
  naming: "date",
  trashOriginals: false,
  watched: [],
  watching: false,
  background: false,
  quitKeeps: false,
};

export type IntakeProblem = "noTarget" | "targetMissing" | "targetReadOnly" | "targetInSource" | "sourceMissing";

export type IntakeReason =
  | "noTrash"
  | "sourceReadOnly"
  | "targetReadOnly"
  | "unreadable"
  | "occupied"
  | "copyFailed"
  | "busy";

export interface IntakePreview {
  photos: number;
  videos: number;
  photoTarget: string;
  videoTarget: string;
  trashOriginals: boolean;
}

export interface IntakeProgress {
  source: string;
  done: number;
  total: number;
}

export interface IntakeDone {
  source: string;
  auto: boolean;
  problem: IntakeProblem | null;
  copied: number;
  same: number;
  trashed: number;
  kept: { path: string; reason: IntakeReason }[];
  targets: string[];
  /** Originals that are in place now and stayed where they were. */
  originals: string[];
  /** Left alone: sorted in before and deleted from the target since (#88). */
  known: string[];
}

export interface IntakeTrashed {
  trashed: number;
  kept: { path: string; reason: IntakeReason }[];
}

/** "Move Originals to Trash" after a run that kept them. */
export async function trashOriginals(paths: string[]): Promise<IntakeTrashed> {
  if (!isTauri()) return { trashed: 0, kept: [] };
  return invoke<IntakeTrashed>("intake_trash_originals", { paths });
}

/** "Sort In Anyway" (#88): sorts in `paths` from `folder` all the same. */
export async function intakeAgain(folder: string, paths: string[], to: string | null = null): Promise<IntakeDone | null> {
  if (!isTauri()) return null;
  return invoke<IntakeDone>("intake_again", { folder, paths, to });
}

/** "Forget" in the settings (#88): how many memory files went to the Trash. */
export async function forgetIntake(): Promise<number> {
  if (!isTauri()) return 0;
  return invoke<number>("intake_forget");
}

export const intake = $state<{ settings: IntakeSettings }>({ settings: { ...DEFAULT_INTAKE } });

export async function loadIntake(): Promise<void> {
  if (isTauri()) intake.settings = await invoke<IntakeSettings>("intake_settings");
}

export async function saveIntake(change: Partial<IntakeSettings>): Promise<void> {
  intake.settings = { ...intake.settings, ...change };
  if (isTauri()) await invoke("set_intake_settings", { settings: intake.settings });
}

/** Whether Lichtkasten starts with the Mac (#119); null where that cannot be said. */
export async function startsWithMac(): Promise<boolean | null> {
  return isTauri() ? invoke<boolean | null>("background_login") : null;
}

/** Switches that on again, or shows the place in System Settings. */
export async function repairStartWithMac(): Promise<void> {
  if (isTauri()) await invoke("background_login_repair");
}

/** The system dialog for a folder; null if cancelled. */
export async function chooseFolder(title: string, start?: string | null): Promise<string | null> {
  if (!isTauri()) return null;
  return invoke<string | null>("choose_target_folder", { title, start: start ?? null });
}

/** Opens the settings at "Sort In". */
export function showIntakeSettings(): void {
  if (isTauri()) void invoke("open_settings", { title: t("settings.title"), section: "intake" });
}

/** The last part of a path, as the Finder names the folder. */
export function folderName(path: string): string {
  const trimmed = path.replace(/\/+$/, "");
  return trimmed.slice(trimmed.lastIndexOf("/") + 1) || trimmed;
}

const pad = (n: number, width = 2) => String(n).padStart(width, "0");

/** Where a photo taken at `date` would go, for the settings: `2026/12/IMG_20261213-095620.jpg`. */
export function exampleTarget(
  folders: IntakeFolders,
  naming: IntakeNaming,
  date: Date,
  original = "DSC_0042",
  extension = "jpg",
): string {
  const [y, m, d] = [date.getFullYear(), pad(date.getMonth() + 1), pad(date.getDate())];
  const dir = { ym: `${y}/${m}/`, ymd: `${y}/${y}-${m}-${d}/`, y: `${y}/`, flat: "" }[folders];
  const time = `${pad(date.getHours())}${pad(date.getMinutes())}${pad(date.getSeconds())}`;
  const stem = naming === "date" ? `IMG_${y}${m}${d}-${time}` : original;
  return `${dir}${stem}.${extension}`;
}
