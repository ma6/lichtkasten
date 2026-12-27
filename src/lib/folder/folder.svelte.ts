// The folder shown in the main window. Rust reads it (folder.rs) and sends
// the photos in batches over a Channel; nothing is copied or imported.

import { DAYS_AROUND, onThisDay, type MonthDay } from "$lib/timeline";
import { mergePoints, nameOf, type MapPoint } from "$lib/map/points";
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { EMPTY, afterRemoval, chosenInOrder, type Selection } from "$lib/grid/selection";
import { filterEntries } from "./filter";
import { settings as appSettings } from "$lib/settings.svelte";
import type { Recipe } from "$lib/edit/recipe";
import { DEFAULT_SORT, groupByDir, isDefaultSort, parseSort, sortEntries, type SortOrder } from "./sort";

export type Kind = "image" | "raw" | "video";

export interface Entry {
  name: string;
  kind: Kind;
  size: number;
  /** Milliseconds since 1970, or null. */
  modified: number | null;
  hasSidecar: boolean;
  /** Stars from the sidecar (#12), 0 to 5. */
  rating: number;
  /** When it was taken, `2023-08-12T14:32:10`, once the index has read it. */
  taken: string | null;
  /** Tags from the sidecar (#16). */
  tags: string[];
  /** Ids of the albums it is in (#19). */
  albums: string[];
  /** The hash of its edit recipe (#20), null if unedited; part of the image URLs. */
  edit: string | null;
  /** Names of the people in it, from the sidecar (#28). */
  people?: string[];
  /** Its caption, from the sidecar (#80). */
  caption?: string;
  /** Where it was taken (#85), worked out from the GPS data. */
  place?: Place;
  /** A Live Photo (#86): its video's name in the same folder. */
  live?: string;
  /** A Motion Photo (#86): a video inside the JPEG. */
  motion?: boolean;
  /** What Vision saw in it (#84): label identifiers, `dog`, `beach`. */
  labels?: string[];
}

/** A town, region and country (src-tauri/src/places.rs), names in English and German. */
export interface Place {
  /** A section of the city, as Warnemünde of Rostock. */
  district?: { en: string; de: string };
  city?: { en: string; de: string };
  region?: { en: string; de: string };
  /** ISO code, `PT`. */
  country: string;
}

/** Capture dates the index read in the background (src-tauri/src/index.rs). */
export interface IndexUpdate {
  folder: string;
  entries: { name: string; taken: string | null; place?: Place; motion?: boolean; labels?: string[] }[];
}

/** Puts capture dates, places and labels (#84) from the index into the open folder's entries. */
export function applyTaken(entries: readonly Entry[], update: IndexUpdate): Entry[] | null {
  const known = new Map(update.entries.map((e) => [e.name, e]));
  let changed = false;
  const next = entries.map((e) => {
    const u = known.get(e.name);
    if (u === undefined) return e;
    const samePlace = JSON.stringify(u.place) === JSON.stringify(e.place);
    const sameLabels = (u.labels ?? []).join(" ") === (e.labels ?? []).join(" ");
    if (u.taken === e.taken && samePlace && !!u.motion === !!e.motion && sameLabels) return e;
    changed = true;
    return { ...e, taken: u.taken, place: u.place, motion: u.motion || undefined, labels: u.labels };
  });
  return changed ? next : null;
}

/** `2023/Urlaub/` for `/Fotos/2023/Urlaub` below `/Fotos`; "" for the folder itself; null if not below it. */
export function subfolderPrefix(root: string, dir: string): string | null {
  if (dir === root) return "";
  const base = root.endsWith("/") ? root : `${root}/`;
  return dir.startsWith(base) ? `${dir.slice(base.length)}/` : null;
}

/**
 * How long news from the index is gathered before the grid takes it (#87):
 * a cold folder of 50,000 photos sends 250 batches, and each one sorts,
 * searches and lays out the whole grid again.
 */
const INDEX_GATHER_MS = 250;
let gathered: { key: string; entries: IndexUpdate["entries"] }[] = [];
let gatherTimer: ReturnType<typeof setTimeout> | undefined;

/** The timeline and the map show all photos of the photo folders, by date. */
function showsAll(): boolean {
  return folder.collection?.kind === "timeline" || folder.collection?.kind === "map";
}

/** Which grid an update was meant for: news for another one is dropped. */
function gridKey(): string {
  return showsAll() ? (folder.collection?.kind as string) : `${folder.path}\n${folder.deep}`;
}

/** `index://updated`: applied when it is about the open folder, or with subfolders (#14) one below it. */
export function onIndexUpdated(update: IndexUpdate): void {
  let entries: IndexUpdate["entries"];
  if (showsAll()) {
    // New photos in the saved folders: read them again, calmly.
    const prefix = subfolderPrefix("/", update.folder) ?? "";
    entries = update.entries.map((e) => ({ ...e, name: prefix + e.name }));
    if (timelineTimer === undefined) {
      timelineTimer = setTimeout(() => {
        timelineTimer = undefined;
        void refreshFolder();
      }, TIMELINE_CALM_MS);
    }
  } else {
    const prefix = subfolderPrefix(folder.path, update.folder);
    if (prefix === null || (prefix !== "" && !folder.deep)) return;
    entries = prefix === "" ? update.entries : update.entries.map((e) => ({ ...e, name: prefix + e.name }));
  }
  gathered.push({ key: gridKey(), entries });
  gatherTimer ??= setTimeout(flushIndexUpdates, INDEX_GATHER_MS);
}

/** Puts what the index sent since the last time into the grid, in one go. */
export function flushIndexUpdates(): void {
  clearTimeout(gatherTimer);
  gatherTimer = undefined;
  const key = gridKey();
  const entries = gathered.filter((g) => g.key === key).flatMap((g) => g.entries);
  gathered = [];
  if (entries.length === 0) return;
  const next = applyTaken(folder.entries, { folder: folder.path, entries });
  if (next) folder.entries = next;
}

export type FailReason = "notFound" | "notAFolder" | "deniedByMacos" | "noPermission" | "other";

export type ScanEvent =
  | { event: "started"; data: { path: string; name: string; writable: boolean } }
  | { event: "batch"; data: { entries: Entry[] } }
  | { event: "finished"; data: { images: number; videos: number; folders: number } }
  | { event: "failed"; data: { reason: FailReason } };

/** How long a scan may take before the grid shows a first, partial list. */
const INTERIM_AFTER_MS = 300;

export type Status = "idle" | "loading" | "done" | "failed";

export interface RecentFolder {
  path: string;
  label: string;
  available: boolean;
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** Names as Finder sorts them: "IMG_2" before "IMG_10", case ignored. */
export function compareNames(a: string, b: string): number {
  return collator.compare(a, b);
}

/** Sorts in place by name, see compareNames. */
export function sortByName<T extends { name: string }>(items: T[]): T[] {
  return items.sort((a, b) => compareNames(a.name, b.name));
}

/** The last part of a path, for the title while the folder loads. */
export function folderName(path: string): string {
  const parts = path.split("/").filter(Boolean);
  return parts.at(-1) ?? path;
}

/**
 * The open folder. `entries` is raw state (#87): with 50,000 photos a deep
 * proxy made a signal for every field of every photo, and each capture
 * date from the index cost a fifth of a second and megabytes. Entries are
 * therefore only ever replaced, never changed in place.
 */
class FolderState {
  status = $state<Status>("idle");
  path = $state("");
  name = $state("");
  writable = $state(true);
  entries = $state.raw<Entry[]>([]);
  images = $state(0);
  videos = $state(0);
  folders = $state(0);
  reason = $state<FailReason | null>(null);
  /** The current photo (keyboard focus, single view), see grid/selection.ts. */
  selected = $state<string | null>(null);
  /** All selected photos (#37); contains `selected`. Replaced, never mutated. */
  chosen = $state<ReadonlySet<string>>(new Set<string>());
  /** Where a ⇧ range starts. */
  anchor = $state<string | null>(null);
  /** Photos whose new stars could not be saved yet (#12). Replaced, never mutated. */
  pending = $state<ReadonlySet<string>>(new Set<string>());
  /** The grid's order (#13), from the folder file `.lichtkasten`. */
  sort = $state<SortOrder>(DEFAULT_SORT);
  /** What the search field holds (#17). */
  query = $state("");
  /** Photos of the subfolders are shown too (#14), from `.lichtkasten`. */
  deep = $state(false);
  /** An album is shown instead of a folder (#19): `path` is then "/". */
  album = $state<{ id: string; name: string } | null>(null);
  /** The timeline, the map or a person instead of a folder (#31, #103, #28): `path` is "/". */
  collection = $state<Collection | null>(null);
  /** On the map (#103): where the photos were taken. */
  points = $state.raw<MapPoint[] | null>(null);
  /** On the map: the names of the photos in the part of it shown; null for all. */
  within = $state.raw<ReadonlySet<string> | null>(null);
}

export const folder = new FolderState();

/**
 * Photos from many folders shown as one (#31, #29, #28), as an album is:
 * the timeline of the saved folders, their photos with a place on the map,
 * the photos of a person. `paths` for a person.
 */
export type Collection = {
  /** `day`: "On This Day" (#83), the photos of today's day in earlier years, or of the days around it (#111). */
  kind: "timeline" | "map" | "person" | "day";
  name: string;
  /** The day chosen in the calendar of "On This Day" (#112); none for today. */
  day?: MonthDay;
  paths?: string[];
  /** A person's faces, for "Not This Person" (#28). */
  faces?: { path: string; idx: number | null; x: number; y: number; w: number; h: number }[];
  /** The person's name; none for a group without one. */
  person?: string | null;
};

/** An album or a collection is shown: photos from many folders under "/". */
export function isVirtual(): boolean {
  return folder.album !== null || folder.collection !== null;
}

/** How long the timeline waits for more news from the index before it reads again. */
const TIMELINE_CALM_MS = 3000;
let timelineTimer: ReturnType<typeof setTimeout> | undefined;

/** The photos as the grid shows them: sorted and narrowed by the search. */
const ordered = $derived.by(() => {
  const sorted = sortEntries(folder.entries, folder.sort);
  return folder.deep ? groupByDir(sorted) : sorted;
});
/** Apart from `ordered`, so typing in the search field does not sort again (#87). */
const matching = $derived(filterEntries(ordered, folder.query, appSettings.labels));
/** And apart from that, so moving the map does not search again (#103). */
const shown = $derived.by(() => {
  const { within } = folder;
  return within === null ? matching : matching.filter((e) => within.has(e.name));
});

/** What the search finds, on the map also outside the part of it shown (#103). */
export function found(): readonly Entry[] {
  return matching;
}

/** The photos in grid order, after sorting (#13) and searching (#17). */
export function visible(): Entry[] {
  return shown as Entry[];
}

function visibleNames(): string[] {
  return shown.map((e) => e.name);
}

/** Sort orders of read-only folders, kept for the session. */
const sessionSorts = new Map<string, SortOrder>();

/** Whether subfolders are shown, for read-only folders, kept for the session. */
const sessionDeep = new Map<string, boolean>();

/** Sort order and subfolders from the folder file, before the scan. */
async function loadFolderSettings(path: string, mine: number) {
  let settings: Record<string, unknown> = {};
  try {
    settings = await invoke<Record<string, unknown>>("folder_settings", { folder: path });
  } catch {
    // No folder file to read: the defaults stay.
  }
  if (mine !== generation) return;
  folder.sort = sessionSorts.get(path) ?? parseSort(settings.sort);
  folder.deep = sessionDeep.get(path) ?? settings.subfolders === true;
}

/** Shows the photos of the subfolders too, or no longer (#14); read again at once. */
export async function setDeep(deep: boolean): Promise<void> {
  if (deep === folder.deep || folder.status === "idle" || isVirtual()) return;
  const path = folder.path;
  folder.deep = deep;
  sessionDeep.set(path, deep);
  if (isTauri() && folder.writable) {
    try {
      await invoke("set_folder_setting", { folder: path, key: "subfolders", value: deep ? true : null });
      sessionDeep.delete(path);
    } catch {
      // Kept for the session.
    }
  }
  if (folder.path === path) await openFolder(path, { keepSelection: true });
}

/** Under which name the session keeps the sort order of what is shown. */
function sortKeyOf(): string {
  if (folder.album) return `album:${folder.album.id}`;
  if (folder.collection) return `${folder.collection.kind}:`;
  return folder.path;
}

/** Sorts the grid; remembered in the folder file, or for the session if it is read-only. */
export async function setSort(order: SortOrder): Promise<void> {
  if (order.key === folder.sort.key && order.desc === folder.sort.desc) return;
  const path = sortKeyOf();
  folder.sort = order;
  sessionSorts.set(path, order);
  if (!isTauri() || !folder.writable || isVirtual()) return;
  try {
    await invoke("set_folder_setting", { folder: path, key: "sort", value: isDefaultSort(order) ? null : order });
    sessionSorts.delete(path);
  } catch {
    // Kept for the session.
  }
}

/** Narrows the grid (#17); the selection keeps only what is still shown. */
export function setQuery(query: string): void {
  folder.query = query;
  keepShown();
}

/**
 * The map shows another part (#103): the grid keeps its photos, and the
 * selection only those. False if they are the same as before.
 */
export function setWithin(names: ReadonlySet<string> | null): boolean {
  const before = folder.within;
  if (before === names) return false;
  if (before && names && before.size === names.size && [...names].every((n) => before.has(n))) return false;
  folder.within = names;
  keepShown();
  return true;
}

function keepShown(): void {
  const names = new Set(visibleNames());
  const chosen = new Set([...folder.chosen].filter((n) => names.has(n)));
  if (chosen.size === folder.chosen.size && (folder.selected === null || names.has(folder.selected))) return;
  const selected = folder.selected !== null && names.has(folder.selected) ? folder.selected : ([...chosen][0] ?? null);
  setSelection({ selected, chosen, anchor: selected });
}

export function selection(): Selection {
  return { selected: folder.selected, chosen: folder.chosen, anchor: folder.anchor };
}

export function setSelection(next: Selection): void {
  folder.selected = next.selected;
  folder.chosen = next.chosen;
  folder.anchor = next.anchor;
}

/** Counts calls, so events of a scan that was overtaken are dropped. */
let generation = 0;

export async function openFolder(path: string, options: { keepSelection?: boolean; select?: string } = {}): Promise<void> {
  const mine = ++generation;
  const again = options.keepSelection && folder.path === path;
  const keep = again ? { selected: folder.selected, query: folder.query } : null;
  Object.assign(folder, {
    status: "loading",
    path,
    name: folderName(path),
    writable: true,
    entries: [],
    images: 0,
    videos: 0,
    folders: 0,
    reason: null,
    selected: null,
    chosen: new Set<string>(),
    anchor: null,
    pending: new Set<string>(),
    sort: again ? folder.sort : (sessionSorts.get(path) ?? DEFAULT_SORT),
    query: keep?.query ?? "",
    deep: again ? folder.deep : (sessionDeep.get(path) ?? false),
    album: null,
    collection: null,
    points: null,
    within: null,
  });
  if (!isTauri()) return;
  if (!again) await loadFolderSettings(path, mine);
  if (mine !== generation) return;

  // Batches are collected outside the state and sorted once at the end, so
  // 100 batches do not cause 100 re-sorts of a growing list.
  let collected: Entry[] = [];
  const started = Date.now();
  const channel = new Channel<ScanEvent>();
  channel.onmessage = (message) => {
    if (mine !== generation) return;
    switch (message.event) {
      case "started":
        folder.path = message.data.path;
        folder.name = message.data.name;
        folder.writable = message.data.writable;
        break;
      case "batch":
        collected = collected.concat(message.data.entries);
        // A slow folder (network, old disk) shows what it has so far. A fast
        // one waits for the end: the order would change under the grid and
        // the first thumbnails would be made for the wrong photos.
        if (folder.entries.length === 0 && Date.now() - started > INTERIM_AFTER_MS)
          folder.entries = sortByName([...collected]);
        break;
      case "finished":
        folder.entries = sortByName(collected);
        folder.images = message.data.images;
        folder.videos = message.data.videos;
        folder.folders = message.data.folders;
        folder.status = "done";
        {
          // The photo kept, or the one asked for ("Show in Folder", #31).
          const chosen = keep?.selected ?? options.select;
          if (chosen && collected.some((e) => e.name === chosen)) {
            setSelection({ selected: chosen, chosen: new Set([chosen]), anchor: chosen });
          }
        }
        break;
      case "failed":
        folder.reason = message.data.reason;
        folder.status = "failed";
        break;
    }
  };
  return invoke("scan_folder", { path, deep: folder.deep, onEvent: channel });
}

/**
 * The fresh list from a re-read, keeping the old objects of unchanged
 * photos, so the grid redraws only what changed. `same` when nothing did.
 */
export function mergeEntries(old: readonly Entry[], fresh: readonly Entry[]): { entries: Entry[]; same: boolean } {
  const byName = new Map(old.map((e) => [e.name, e]));
  let same = old.length === fresh.length;
  const entries = fresh.map((entry, i) => {
    const before = byName.get(entry.name);
    // Every field counts: size, mtime, sidecar and (#12) stars.
    const unchanged = before !== undefined && JSON.stringify(before) === JSON.stringify(entry);
    if (!unchanged || old[i] !== before) same = false;
    return unchanged ? before : entry;
  });
  return { entries, same };
}

let refreshing = false;
let refreshAgain = false;

/**
 * Reads the open folder again, quietly, after the Finder or another app
 * changed it (#11): new photos appear, removed ones go, changed ones get a
 * new thumbnail (their mtime is in its URL). The selection stays where it
 * can. At most one re-read runs; calls meanwhile make one more afterwards.
 */
export async function refreshFolder(): Promise<void> {
  if (folder.status !== "done" || !isTauri()) return;
  if (folder.album) return refreshAlbum();
  if (folder.collection) return refreshCollection();
  if (refreshing) {
    refreshAgain = true;
    return;
  }
  refreshing = true;
  try {
    do {
      refreshAgain = false;
      await rescan();
    } while (refreshAgain);
  } finally {
    refreshing = false;
  }
}

function rescan(): Promise<void> {
  const mine = generation;
  const path = folder.path;
  let collected: Entry[] = [];
  return new Promise((resolve) => {
    const channel = new Channel<ScanEvent>();
    channel.onmessage = (message) => {
      // Another folder opened meanwhile: this result is stale.
      if (mine !== generation || folder.path !== path) {
        if (message.event === "finished" || message.event === "failed") resolve();
        return;
      }
      if (message.event === "started") folder.writable = message.data.writable;
      else if (message.event === "batch") collected = collected.concat(message.data.entries);
      else if (message.event === "finished") {
        const before = visibleNames();
        const merged = mergeEntries(folder.entries, sortByName(collected));
        if (!merged.same) {
          folder.entries = merged.entries;
          setSelection(folder.selected === null ? EMPTY : afterRemoval(selection(), before, visibleNames()));
        }
        folder.images = message.data.images;
        folder.videos = message.data.videos;
        folder.folders = message.data.folders;
        resolve();
      } else if (message.event === "failed") {
        // The folder itself is gone or unreadable now: say so, as on opening.
        folder.reason = message.data.reason;
        folder.status = "failed";
        resolve();
      }
    };
    invoke("scan_folder", { path, deep: folder.deep, onEvent: channel }).catch(() => resolve());
  });
}

/** Back to the start screen. */
export function closeFolder(): void {
  generation++;
  if (isTauri()) void invoke("cancel_scan");
  Object.assign(folder, {
    status: "idle",
    path: "",
    name: "",
    entries: [],
    reason: null,
    album: null,
    collection: null,
    points: null,
    within: null,
  });
}

/** Why a move to the Trash or its undo failed (src-tauri/src/trash.rs). */
export type TrashError =
  | "notFound"
  | "readOnly"
  | "noTrash"
  | "nothingToUndo"
  | "occupied"
  | "goneFromTrash"
  | "other";

const TRASH_ERRORS: readonly TrashError[] = [
  "notFound",
  "readOnly",
  "noTrash",
  "nothingToUndo",
  "occupied",
  "goneFromTrash",
  "other",
];

function trashError(error: unknown): TrashError {
  return TRASH_ERRORS.includes(error as TrashError) ? (error as TrashError) : "other";
}

/** The list with `entry` in its place by name (replacing one of the same name). */
export function insertEntry(entries: Entry[], entry: Entry): Entry[] {
  const rest = entries.filter((e) => e.name !== entry.name);
  const index = rest.findIndex((e) => compareNames(e.name, entry.name) > 0);
  return index < 0 ? [...rest, entry] : [...rest.slice(0, index), entry, ...rest.slice(index)];
}

function count(kind: Kind, delta: number) {
  if (kind === "video") folder.videos += delta;
  else folder.images += delta;
}

export type TrashResult = { ok: true; names: string[] } | { ok: false; error: TrashError };

/** Moves the selected photos to the Trash (#36, #37); then the next one is selected. */
export async function trashSelected(): Promise<TrashResult | null> {
  const names = chosenInOrder(selection(), visibleNames());
  if (names.length === 0 && folder.selected !== null) names.push(folder.selected);
  return trashNames(names);
}

/** Moves these photos of the open folder to the Trash, as one step for ⌘Z (also "Tidy Up", #42, #43). */
export async function trashNames(names: string[]): Promise<TrashResult | null> {
  const path = folder.path;
  const before = visibleNames();
  if (names.length === 0 || folder.status !== "done") return null;
  let moved: string[];
  try {
    moved = await invoke("trash_photos", { folder: path, names });
  } catch (error) {
    return { ok: false, error: trashError(error) };
  }
  remember({ kind: "trash" });
  if (folder.path === path) {
    const gone = new Set(moved);
    for (const entry of folder.entries) if (gone.has(entry.name)) count(entry.kind, -1);
    folder.entries = folder.entries.filter((e) => !gone.has(e.name));
    setSelection(afterRemoval(selection(), before, visibleNames()));
  }
  return { ok: true, names: moved };
}

/** Takes the newest move to the Trash back; selects the photos if their folder is open. */
export async function undoTrash(): Promise<TrashResult> {
  let restored: { folder: string; entries: Entry[] };
  try {
    restored = await invoke("undo_trash");
  } catch (error) {
    return { ok: false, error: trashError(error) };
  }
  // With subfolders (#14) a photo can come back into one of them.
  const prefix = restored.folder === folder.path ? "" : subfolderPrefix(folder.path, restored.folder);
  const back = restored.entries.map((e) => ({ ...e, name: (prefix ?? "") + e.name }));
  const names = back.map((e) => e.name);
  if (prefix !== null && (prefix === "" || folder.deep) && folder.status === "done" && names.length > 0) {
    let entries = folder.entries;
    for (const entry of back) {
      if (!entries.some((e) => e.name === entry.name)) count(entry.kind, 1);
      entries = insertEntry(entries, entry);
    }
    folder.entries = entries;
    setSelection({ selected: names[0], chosen: new Set(names), anchor: names[0] });
  }
  return { ok: true, names };
}

// --- Stars (#12) ------------------------------------------------------

/** Why stars could not be saved (src-tauri/src/sidecar.rs). */
export type SidecarError = "readOnly" | "notFound" | "unreadable" | "other";

export type RateResult =
  | { ok: true; names: string[]; stars: number; failed: { name: string; error: SidecarError }[] }
  | { ok: false; error: "readOnly" | "nothing" };

/** One step ⌘Z can take back, newest last. */
type Step =
  | { kind: "trash" }
  | { kind: "stars"; folder: string; previous: [string, number][] }
  | { kind: "tags"; folder: string; previous: [string, string[]][] }
  | { kind: "caption"; folder: string; name: string; before: string }
  | { kind: "rename"; folder: string; from: string; to: string }
  | { kind: "move"; moves: { from: string; to: string }[] }
  | { kind: "copy"; copies: string[] }
  | { kind: "edit"; folder: string; name: string; before: Recipe | null }
  | { kind: "rotate"; folder: string; names: string[]; quarters: number };

const history: Step[] = [];
/** As many steps as Rust keeps for the Trash (trash.rs). */
const HISTORY_MAX = 50;

function remember(step: Step) {
  history.push(step);
  if (history.length > HISTORY_MAX) history.shift();
}

/** Photos with the same stars, so one call can set them all. */
export function byStars(previous: readonly [string, number][]): Map<number, string[]> {
  const groups = new Map<number, string[]>();
  for (const [name, stars] of previous) groups.set(stars, [...(groups.get(stars) ?? []), name]);
  return groups;
}

function setStarsLocally(names: readonly string[], stars: number) {
  const set = new Set(names);
  folder.entries = folder.entries.map((e) => (set.has(e.name) && e.rating !== stars ? { ...e, rating: stars } : e));
}

async function write(path: string, names: string[], stars: number): Promise<{ name: string; error: SidecarError }[]> {
  const results = await invoke<{ name: string; error: SidecarError | null }[]>("update_sidecars", {
    folder: path,
    names,
    change: { kind: "rating", stars },
  });
  return results.filter((r) => r.error !== null) as { name: string; error: SidecarError }[];
}

function markFailed(path: string, names: readonly string[], failed: { name: string; error: SidecarError }[]) {
  if (folder.path !== path) return;
  const pending = new Set(folder.pending);
  for (const name of names) pending.delete(name);
  for (const f of failed) if (f.error !== "notFound") pending.add(f.name);
  folder.pending = pending;
  // The first real write has the final word on whether we may write here.
  if (failed.some((f) => f.error === "readOnly")) folder.writable = false;
}

/**
 * Gives the selected photos (or `names`) `stars`, 0 to 5. Shown at once;
 * a photo whose sidecar could not be written stays marked in
 * `folder.pending` until it is written or discarded.
 */
export async function rate(stars: number, names?: string[]): Promise<RateResult> {
  const path = folder.path;
  const all = folder.entries.map((e) => e.name);
  const targets = (names ?? chosenInOrder(selection(), all)).filter((n) => {
    const entry = folder.entries.find((e) => e.name === n);
    return entry !== undefined && entry.kind !== "video";
  });
  if (folder.status !== "done" || targets.length === 0) return { ok: false, error: "nothing" };
  if (!folder.writable) return { ok: false, error: "readOnly" };
  const previous: [string, number][] = targets.map((n) => [n, folder.entries.find((e) => e.name === n)?.rating ?? 0]);
  setStarsLocally(targets, stars);
  if (!isTauri()) return { ok: true, names: targets, stars, failed: [] };
  const failed = await write(path, targets, stars);
  markFailed(path, targets, failed);
  remember({ kind: "stars", folder: path, previous });
  return { ok: true, names: targets, stars, failed };
}

/** "Try Again" after a failed write: the stars shown are written once more. */
export async function retryPending(): Promise<{ name: string; error: SidecarError }[]> {
  const path = folder.path;
  const failed: { name: string; error: SidecarError }[] = [];
  for (const [stars, names] of byStars(
    folder.entries.filter((e) => folder.pending.has(e.name)).map((e) => [e.name, e.rating] as [string, number]),
  )) {
    failed.push(...(await write(path, names, stars)));
  }
  markFailed(path, [...folder.pending], failed);
  return failed;
}

/** "Discard": show the stars the files hold again. */
export async function discardPending(): Promise<void> {
  const path = folder.path;
  const names = [...folder.pending];
  folder.pending = new Set();
  if (!isTauri() || names.length === 0) return;
  const fields = await invoke<{ name: string; rating: number }[]>("sidecar_fields", { folder: path, names });
  if (folder.path !== path) return;
  for (const [stars, group] of byStars(fields.map((f) => [f.name, f.rating]))) setStarsLocally(group, stars);
}

export type UndoResult =
  | { kind: "trash"; result: TrashResult }
  | { kind: "stars"; names: string[] }
  | { kind: "tags"; names: string[] }
  | { kind: "caption"; ok: boolean }
  | { kind: "rename"; ok: boolean; name: string }
  | { kind: "move"; back: number; failed: number }
  | { kind: "copy"; trashed: number }
  | { kind: "edit"; ok: boolean; names: string[] }
  | { kind: "nothing" };

/** ⌘Z: takes back the newest move to the Trash or change of stars. */
export async function undoLast(): Promise<UndoResult> {
  const step = history.pop();
  if (!step) {
    // Moves from before this list existed still sit in Rust's stack.
    const result = await undoTrash();
    return result.ok ? { kind: "trash", result } : { kind: "nothing" };
  }
  if (step.kind === "trash") return { kind: "trash", result: await undoTrash() };
  if (step.kind === "edit") {
    const ok = await writeEdit(step.folder, step.name, step.before);
    return { kind: "edit", ok, names: [step.name] };
  }
  if (step.kind === "rotate") {
    const failed = await turn(step.folder, step.names, -step.quarters);
    return { kind: "edit", ok: failed.length === 0, names: step.names };
  }
  if (step.kind === "rename") {
    const back = baseName(step.from);
    if (!isTauri()) return { kind: "rename", ok: true, name: back };
    try {
      await invoke("rename_photo", { folder: step.folder, name: step.to, newName: back });
    } catch {
      return { kind: "rename", ok: false, name: back };
    }
    if (folder.path === step.folder) renameLocally(step.to, step.from);
    return { kind: "rename", ok: true, name: back };
  }
  if (step.kind === "move") {
    let back = 0;
    let failed = 0;
    const byDir = new Map<string, string[]>();
    for (const move of step.moves) {
      const dir = parentOf(move.from);
      byDir.set(dir, [...(byDir.get(dir) ?? []), move.to]);
    }
    for (const [dir, paths] of byDir) {
      const results = isTauri() ? await invoke<Moved[]>("move_photos", { paths, target: dir }) : [];
      back += results.filter((r) => r.to !== null).length;
      failed += results.filter((r) => r.to === null).length;
    }
    await refreshFolder();
    return { kind: "move", back, failed };
  }
  if (step.kind === "copy") {
    // Copies go to the Trash, never away for good.
    let trashed = 0;
    const byDir = new Map<string, string[]>();
    for (const copy of step.copies) byDir.set(parentOf(copy), [...(byDir.get(parentOf(copy)) ?? []), baseName(copy)]);
    for (const [dir, names] of byDir) {
      try {
        trashed += isTauri() ? (await invoke<string[]>("trash_photos", { folder: dir, names })).length : 0;
      } catch {
        // Gone or read-only meanwhile: what is left stays.
      }
    }
    await refreshFolder();
    return { kind: "copy", trashed };
  }
  if (step.kind === "caption") {
    return { kind: "caption", ok: await writeCaption(step.folder, step.name, step.before) };
  }
  if (step.kind === "tags") {
    const names = step.previous.map(([n]) => n);
    if (folder.path === step.folder) setTagsLocally(step.previous);
    if (isTauri()) {
      const groups = new Map<string, string[]>();
      for (const [name, tags] of step.previous) {
        const key = JSON.stringify(tags);
        groups.set(key, [...(groups.get(key) ?? []), name]);
      }
      for (const [key, group] of groups) {
        await invoke("update_sidecars", { folder: step.folder, names: group, change: { kind: "setTags", tags: JSON.parse(key) } });
      }
    }
    return { kind: "tags", names };
  }
  const names = step.previous.map(([n]) => n);
  if (folder.path === step.folder) {
    for (const [stars, group] of byStars(step.previous)) setStarsLocally(group, stars);
  }
  if (isTauri()) {
    for (const [stars, group] of byStars(step.previous)) {
      const failed = await write(step.folder, group, stars);
      markFailed(step.folder, group, failed);
    }
  }
  return { kind: "stars", names };
}

// --- Tags (#16) -------------------------------------------------------

/** Tags differ only in case: "Meer" and "meer" are one tag (as in sidecar.rs). */
export function sameTag(a: string, b: string): boolean {
  return a.toLowerCase() === b.toLowerCase();
}

/** A photo's tags after adding or removing one, as Rust will write them. */
export function withTag(tags: readonly string[], change: TagChange): string[] {
  const tag = change.tag.trim();
  if (change.kind === "removeTag") return tags.filter((t) => !sameTag(t, tag));
  if (tag === "" || tags.some((t) => sameTag(t, tag))) return [...tags];
  return [...tags, tag];
}

/** The tags all `entries` have (in the first one's order), and whether some have more. */
export function commonTags(entries: readonly Pick<Entry, "tags">[]): { common: string[]; partial: boolean } {
  if (entries.length === 0) return { common: [], partial: false };
  const [first, ...rest] = entries;
  const common = first.tags.filter((tag) => rest.every((e) => e.tags.some((t) => sameTag(t, tag))));
  const partial = entries.some((e) => e.tags.length > common.length);
  return { common, partial };
}

export type TagChange = { kind: "addTag"; tag: string } | { kind: "removeTag"; tag: string };

export type TagResult = { ok: true; names: string[]; failed: string[] } | { ok: false; error: "readOnly" | "nothing" };

function setTagsLocally(tags: readonly [string, string[]][]) {
  const byName = new Map(tags);
  folder.entries = folder.entries.map((e) => {
    const next = byName.get(e.name);
    return next && JSON.stringify(next) !== JSON.stringify(e.tags) ? { ...e, tags: next } : e;
  });
}

/** Shows what the sidecars of `names` say now, after a write failed. */
async function reloadFields(path: string, names: string[]) {
  const fields = await invoke<{ name: string; rating: number; tags: string[] }[]>("sidecar_fields", { folder: path, names });
  if (folder.path !== path) return;
  setTagsLocally(fields.map((f) => [f.name, f.tags]));
}

/** Adds a tag to `names` or removes it, shown at once; ⌘Z takes it back. */
export async function changeTags(change: TagChange, names: string[]): Promise<TagResult> {
  const path = folder.path;
  const targets = names.filter((n) => folder.entries.some((e) => e.name === n && e.kind !== "video"));
  if (folder.status !== "done" || targets.length === 0 || change.tag.trim() === "") return { ok: false, error: "nothing" };
  if (!folder.writable) return { ok: false, error: "readOnly" };
  const previous: [string, string[]][] = targets.map((n) => [n, folder.entries.find((e) => e.name === n)?.tags ?? []]);
  setTagsLocally(previous.map(([n, tags]) => [n, withTag(tags, change)]));
  if (!isTauri()) return { ok: true, names: targets, failed: [] };
  const results = await invoke<{ name: string; error: SidecarError | null }[]>("update_sidecars", {
    folder: path,
    names: targets,
    change,
  });
  const failed = results.filter((r) => r.error !== null && r.error !== "notFound");
  if (failed.some((f) => f.error === "readOnly") && folder.path === path) folder.writable = false;
  if (failed.length > 0) await reloadFields(path, failed.map((f) => f.name));
  remember({ kind: "tags", folder: path, previous });
  return { ok: true, names: targets, failed: failed.map((f) => f.name) };
}

// --- Caption (#80) --------------------------------------------------------

/** A caption as one line, the way Rust writes it (sidecar.rs `one_line`). */
export function oneLine(text: string): string {
  return text.split(/\s+/).filter(Boolean).join(" ");
}

function setCaptionLocally(path: string, name: string, caption: string) {
  if (folder.path !== path) return;
  folder.entries = folder.entries.map((e) =>
    e.name === name && (e.caption ?? "") !== caption ? { ...e, caption: caption || undefined } : e,
  );
}

/** Writes the caption, shown at once; false (and the old one back) if it failed. */
async function writeCaption(path: string, name: string, caption: string): Promise<boolean> {
  const before = folder.entries.find((e) => e.name === name)?.caption ?? "";
  setCaptionLocally(path, name, caption);
  if (!isTauri()) return true;
  const [result] = await invoke<{ name: string; error: SidecarError | null }[]>("update_sidecars", {
    folder: path,
    names: [name],
    change: { kind: "caption", caption },
  });
  if (!result || result.error === null) return true;
  if (result.error === "readOnly" && folder.path === path) folder.writable = false;
  setCaptionLocally(path, name, before);
  return false;
}

export type CaptionResult = { ok: true; changed: boolean } | { ok: false; error: "readOnly" | "nothing" | "failed" };

/** Gives the photo `name` a caption (empty takes it away); ⌘Z takes it back. */
export async function setCaption(name: string, text: string): Promise<CaptionResult> {
  const path = folder.path;
  const entry = folder.entries.find((e) => e.name === name);
  if (folder.status !== "done" || !entry || entry.kind === "video") return { ok: false, error: "nothing" };
  if (!folder.writable) return { ok: false, error: "readOnly" };
  const caption = oneLine(text);
  const before = entry.caption ?? "";
  if (caption === before) return { ok: true, changed: false };
  if (!(await writeCaption(path, name, caption))) return { ok: false, error: folder.writable ? "failed" : "readOnly" };
  remember({ kind: "caption", folder: path, name, before });
  return { ok: true, changed: true };
}

// --- Rename and move (#27) ----------------------------------------------

/** Why a rename or move failed (src-tauri/src/files.rs). */
export type FileError = "notFound" | "occupied" | "readOnly" | "invalidName" | "other";

interface Moved {
  from: string;
  to: string | null;
  error: FileError | null;
}

/** The last part of a name or path: `IMG_1.jpg` of `2023/IMG_1.jpg`. */
export function baseName(name: string): string {
  return name.slice(name.lastIndexOf("/") + 1);
}

/** The folder part of a path: `/Fotos/2023` of `/Fotos/2023/IMG_1.jpg`. */
export function parentOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i <= 0 ? "/" : path.slice(0, i);
}

/** The full path of a photo of the open folder. */
export function pathIn(root: string, name: string): string {
  return root.endsWith("/") ? root + name : `${root}/${name}`;
}

/** `Strand.jpg` for `IMG_1.jpg` and the stem `Strand`; the extension stays. */
export function renamed(name: string, stem: string): string {
  const base = baseName(name);
  const dot = base.lastIndexOf(".");
  return dot > 0 ? `${stem}${base.slice(dot)}` : stem;
}

function renameLocally(from: string, to: string) {
  folder.entries = folder.entries.map((e) => (e.name === from ? { ...e, name: to } : e));
  const swap = (n: string | null) => (n === from ? to : n);
  setSelection({
    selected: swap(folder.selected),
    chosen: new Set([...folder.chosen].map((n) => swap(n) as string)),
    anchor: swap(folder.anchor),
  });
  folder.pending = new Set([...folder.pending].map((n) => swap(n) as string));
  // On the map it stays where it was taken.
  if (folder.within?.has(from)) folder.within = new Set([...folder.within].map((n) => swap(n) as string));
  if (folder.points) folder.points = folder.points.map((p) => (nameOf(p) === from ? { ...p, path: `/${to}` } : p));
}

/** Gives photo `name` the file name `newName` (same extension); ⌘Z takes it back. */
export async function renamePhoto(name: string, newName: string): Promise<{ ok: true } | { ok: false; error: FileError }> {
  const path = folder.path;
  if (baseName(name) === newName) return { ok: true };
  if (!folder.writable) return { ok: false, error: "readOnly" };
  const dir = name.includes("/") ? name.slice(0, name.lastIndexOf("/") + 1) : "";
  const to = dir + newName;
  if (isTauri()) {
    try {
      await invoke("rename_photo", { folder: path, name, newName });
    } catch (error) {
      return { ok: false, error: (typeof error === "string" ? error : "other") as FileError };
    }
  }
  if (folder.path === path) renameLocally(name, to);
  remember({ kind: "rename", folder: path, from: name, to });
  return { ok: true };
}

export type MoveResult = { moved: string[]; failed: { name: string; error: FileError }[] };

/** Moves photos of the open folder into `target`; ⌘Z brings them back. */
export async function movePhotos(names: string[], target: string): Promise<MoveResult> {
  const path = folder.path;
  if (names.length === 0 || !isTauri()) return { moved: [], failed: [] };
  const byPath = new Map(names.map((n) => [pathIn(path, n), n]));
  const results = await invoke<Moved[]>("move_photos", { paths: [...byPath.keys()], target });
  const done = results.filter((r) => r.to !== null && r.to !== r.from);
  const moved = done.map((r) => byPath.get(r.from) ?? r.from);
  const failed = results
    .filter((r) => r.error !== null)
    .map((r) => ({ name: byPath.get(r.from) ?? r.from, error: r.error as FileError }));
  if (done.length > 0) remember({ kind: "move", moves: done.map((r) => ({ from: r.from, to: r.to as string })) });
  if (isVirtual() && folder.path === path && done.length > 0) {
    // In an album or the timeline the photos stay; only their place changes.
    for (const r of done) renameLocally(byPath.get(r.from) ?? r.from, (r.to as string).replace(/^\/+/, ""));
    return { moved, failed };
  }
  if (folder.path === path && moved.length > 0) {
    const gone = new Set(moved);
    const before = visibleNames();
    for (const entry of folder.entries) if (gone.has(entry.name)) count(entry.kind, -1);
    folder.entries = folder.entries.filter((e) => !gone.has(e.name));
    setSelection(afterRemoval(selection(), before, visibleNames()));
    // Into a subfolder that is shown (#14): they come back under it.
    if (folder.deep && subfolderPrefix(path, target) !== null) void refreshFolder();
  }
  return { moved, failed };
}

/** Moves photos from any folders into `target`, for the tray (#73); ⌘Z
 * brings them back. `moved` and `failed` name them by their old paths. */
export async function movePaths(paths: string[], target: string): Promise<MoveResult> {
  if (paths.length === 0 || !isTauri()) return { moved: [], failed: [] };
  const results = await invoke<Moved[]>("move_photos", { paths, target });
  const done = results.filter((r) => r.to !== null && r.to !== r.from);
  const failed = results.filter((r) => r.error !== null).map((r) => ({ name: r.from, error: r.error as FileError }));
  if (done.length > 0) {
    remember({ kind: "move", moves: done.map((r) => ({ from: r.from, to: r.to as string })) });
    void refreshFolder();
  }
  return { moved: done.map((r) => r.from), failed };
}

/** Copies photos into `target` (⌥-drag onto a folder, #74); ⌘Z puts the
 * copies in the Trash. `moved` names the originals by their paths. */
export async function copyPaths(paths: string[], target: string): Promise<MoveResult> {
  if (paths.length === 0 || !isTauri()) return { moved: [], failed: [] };
  const results = await invoke<Moved[]>("copy_photos", { paths, target });
  const done = results.filter((r) => r.to !== null);
  const failed = results.filter((r) => r.error !== null).map((r) => ({ name: r.from, error: r.error as FileError }));
  if (done.length > 0) {
    remember({ kind: "copy", copies: done.map((r) => r.to as string) });
    void refreshFolder();
  }
  return { moved: done.map((r) => r.from), failed };
}

// --- Albums (#19) -------------------------------------------------------

function countKinds(entries: readonly Entry[]) {
  folder.images = entries.filter((e) => e.kind !== "video").length;
  folder.videos = entries.length - folder.images;
}

/**
 * Shows an album: its photos from every folder Lichtkasten knows, named by
 * their path below "/" and grouped by folder, as with subfolders (#14).
 */
export async function openAlbum(album: { id: string; name: string }): Promise<void> {
  const mine = ++generation;
  if (isTauri()) void invoke("cancel_scan");
  Object.assign(folder, {
    status: "loading",
    path: "/",
    name: album.name,
    writable: true,
    entries: [],
    images: 0,
    videos: 0,
    folders: 0,
    reason: null,
    selected: null,
    chosen: new Set<string>(),
    anchor: null,
    pending: new Set<string>(),
    sort: sessionSorts.get(`album:${album.id}`) ?? DEFAULT_SORT,
    query: "",
    deep: true,
    album,
    collection: null,
    points: null,
    within: null,
  });
  const entries = isTauri() ? await invoke<Entry[]>("album_entries", { id: album.id }) : [];
  if (mine !== generation) return;
  folder.entries = sortByName(entries);
  countKinds(entries);
  folder.status = "done";
}

async function refreshAlbum(): Promise<void> {
  const album = folder.album;
  if (!album) return;
  const mine = generation;
  const entries = await invoke<Entry[]>("album_entries", { id: album.id });
  if (mine !== generation || folder.album?.id !== album.id) return;
  const before = visibleNames();
  const merged = mergeEntries(folder.entries, sortByName(entries));
  if (merged.same) return;
  folder.entries = merged.entries;
  countKinds(merged.entries);
  setSelection(folder.selected === null ? EMPTY : afterRemoval(selection(), before, visibleNames()));
}

// --- Collections (#31, #29, #28) ----------------------------------------

/** Where the timeline starts: newest first, by month. */
const TIMELINE_SORT: SortOrder = { key: "taken", desc: true };

/** The map's photos (#103): their places first, so the map need not wait for the entries. */
async function mapEntries(mine: number): Promise<Entry[]> {
  const points = mergePoints(folder.points, await invoke<MapPoint[]>("map_points"));
  if (mine !== generation) return [];
  folder.points = points;
  return invoke<Entry[]>("collection_entries", { paths: points.map((p) => p.path) });
}

function collectionEntries(collection: Collection): Promise<Entry[]> {
  if (!isTauri()) return Promise.resolve([]);
  if (collection.kind === "map") return mapEntries(generation);
  if (collection.kind === "day")
    return invoke<Entry[]>("timeline_entries").then((all) => {
      // Read only now, so the last choice counts when it changes meanwhile.
      const spread = appSettings.dayRange === "around" ? DAYS_AROUND : 0;
      return onThisDay(all, new Date(), spread, collection.day).flatMap((y) => y.entries);
    });
  return collection.kind === "timeline"
    ? invoke<Entry[]>("timeline_entries")
    : invoke<Entry[]>("collection_entries", { paths: collection.paths ?? [] });
}

/**
 * Shows a collection. The timeline is sorted by date with a heading per
 * month, the map's photos by date without; a person is grouped by folder,
 * as an album is.
 */
export async function openCollection(collection: Collection): Promise<void> {
  const mine = ++generation;
  if (isTauri()) void invoke("cancel_scan");
  // "On This Day" goes by date too, with a heading per year.
  const dated = collection.kind !== "person";
  Object.assign(folder, {
    status: "loading",
    path: "/",
    name: collection.name,
    writable: true,
    entries: [],
    images: 0,
    videos: 0,
    folders: 0,
    reason: null,
    selected: null,
    chosen: new Set<string>(),
    anchor: null,
    pending: new Set<string>(),
    sort: sessionSorts.get(`${collection.kind}:`) ?? (dated ? TIMELINE_SORT : DEFAULT_SORT),
    query: "",
    deep: !dated,
    album: null,
    collection,
    points: null,
    within: null,
  });
  const entries = await collectionEntries(collection);
  if (mine !== generation) return;
  folder.entries = sortByName(entries);
  countKinds(entries);
  folder.status = "done";
}

/** Reads the collection shown again; the selection stays where it can. */
export async function refreshCollection(): Promise<void> {
  const collection = folder.collection;
  if (!collection) return;
  const mine = generation;
  const entries = await collectionEntries(collection);
  if (mine !== generation || folder.collection !== collection) return;
  const before = visibleNames();
  const merged = mergeEntries(folder.entries, sortByName(entries));
  if (merged.same) return;
  folder.entries = merged.entries;
  countKinds(merged.entries);
  setSelection(folder.selected === null ? EMPTY : afterRemoval(selection(), before, visibleNames()));
}

/** The album shown was renamed. */
export function albumRenamed(id: string, name: string): void {
  if (folder.album?.id === id) {
    folder.album = { id, name };
    folder.name = name;
  }
}

// --- Edits (#20) ----------------------------------------------------------

function setEditLocally(path: string, tags: readonly [string, string | null][]) {
  if (folder.path !== path) return;
  const byName = new Map(tags);
  folder.entries = folder.entries.map((e) => {
    const next = byName.get(e.name);
    return next !== undefined && next !== e.edit ? { ...e, edit: next } : e;
  });
}

async function writeEdit(path: string, name: string, recipe: Recipe | null): Promise<boolean> {
  if (!isTauri()) return true;
  try {
    const tag = await invoke<string | null>("save_edit", { path: pathIn(path, name), recipe });
    setEditLocally(path, [[name, tag]]);
    return true;
  } catch (error) {
    if (error === "readOnly" && folder.path === path) folder.writable = false;
    return false;
  }
}

/** The recipe in the sidecar of a photo of the open folder; null if unedited. */
export async function loadRecipe(name: string): Promise<Recipe | null> {
  if (!isTauri()) return null;
  return invoke<Recipe | null>("edit_recipe", { path: pathIn(folder.path, name) });
}

/** "Done" in the edit view: writes the recipe (null: the original); ⌘Z takes it back as one step. */
export async function saveEdit(name: string, recipe: Recipe | null, before: Recipe | null): Promise<boolean> {
  const path = folder.path;
  const ok = await writeEdit(path, name, recipe);
  if (ok) remember({ kind: "edit", folder: path, name, before });
  return ok;
}

/** Turns photos and shows their new thumbnails; returns those that failed. */
async function turn(path: string, names: string[], quarters: number): Promise<string[]> {
  if (!isTauri()) return [];
  const byPath = new Map(names.map((n) => [pathIn(path, n), n]));
  const results = await invoke<{ path: string; edit: string | null; error: SidecarError | null }[]>("rotate_photos", {
    paths: [...byPath.keys()],
    quarters,
  });
  setEditLocally(
    path,
    results.map((r) => [byPath.get(r.path) ?? r.path, r.edit]),
  );
  const failed = results.filter((r) => r.error !== null);
  if (failed.some((r) => r.error === "readOnly") && folder.path === path) folder.writable = false;
  return failed.map((r) => byPath.get(r.path) ?? r.path);
}

export type RotateResult = { ok: true; names: string[]; failed: string[] } | { ok: false; error: "readOnly" | "nothing" };

/** ⌘R, ⌥⌘R: the chosen photos (or `names`) a quarter turn on (1) or back (-1). */
export async function rotatePhotos(quarters: number, names?: string[]): Promise<RotateResult> {
  const path = folder.path;
  const all = folder.entries.map((e) => e.name);
  const targets = (names ?? chosenInOrder(selection(), all)).filter((n) =>
    folder.entries.some((e) => e.name === n && e.kind !== "video"),
  );
  if (folder.status !== "done" || targets.length === 0) return { ok: false, error: "nothing" };
  if (!folder.writable) return { ok: false, error: "readOnly" };
  const failed = await turn(path, targets, quarters);
  const done = targets.filter((n) => !failed.includes(n));
  if (done.length > 0) remember({ kind: "rotate", folder: path, names: done, quarters });
  return { ok: true, names: done, failed };
}
