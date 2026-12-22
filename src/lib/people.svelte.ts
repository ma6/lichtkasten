// The people of the photo folders, shared (#53): read once with
// people_list while face recognition is on, again a little after faces or
// names change. The details beside a photo name who is in it from here.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Person } from "$lib/components/PeopleView.svelte";
import { settings } from "$lib/settings.svelte";
import { peopleByPath } from "$lib/people";

/** Read again at most this often while faces change. */
const RELOAD_MS = 2000;

export const knownPeople = $state({ byPath: new Map<string, Person[]>() });

let listening = false;
let timer: ReturnType<typeof setTimeout> | undefined;
let loadedFor: boolean | null = null;

async function load() {
  loadedFor = settings.faces;
  if (!isTauri() || !settings.faces) {
    knownPeople.byPath = new Map();
    return;
  }
  knownPeople.byPath = peopleByPath(await invoke<Person[]>("people_list"));
}

function loadSoon() {
  if (timer !== undefined) return;
  timer = setTimeout(() => {
    timer = undefined;
    void load();
  }, RELOAD_MS);
}

/** Starts keeping the people; call from an effect, it reads settings.faces. */
export function watchPeople() {
  const on = settings.faces;
  if (!listening && isTauri()) {
    listening = true;
    void listen("faces://changed", loadSoon);
  }
  if (loadedFor !== on) void load();
}

/** The named people recognised or named in a photo. */
export function peopleIn(path: string): Person[] {
  return knownPeople.byPath.get(path) ?? [];
}
