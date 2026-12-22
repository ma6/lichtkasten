// Naming the people on chosen photos (#51).
import type { FaceRef, Person } from "$lib/components/PeopleView.svelte";

/** A face on the chosen photos with the name it has now. */
export interface PhotoFace extends FaceRef {
  name: string | null;
}

/** Alike faces and the name they likely share. */
export interface PhotoGroup {
  name: string | null;
  faces: PhotoFace[];
  /** Without a name: a person they look somewhat like, to offer. */
  suggestion: string | null;
}

/** Faces to give one name (null takes it away). */
export interface NameChange {
  faces: FaceRef[];
  name: string | null;
}

/** The changes the fields ask for: only faces whose name differs, none left out. */
export function changesOf(groups: PhotoGroup[], values: string[], left: Set<string>): NameChange[] {
  const byName = new Map<string | null, FaceRef[]>();
  groups.forEach((group, i) => {
    const name = (values[i] ?? "").trim() || null;
    for (const face of group.faces) {
      if (left.has(faceKey(face)) || face.name === name) continue;
      const list = byName.get(name) ?? [];
      list.push(face);
      byName.set(name, list);
    }
  });
  return [...byName].map(([name, faces]) => ({ name, faces }));
}

export function faceKey(face: FaceRef): string {
  return `${face.path}#${face.idx}`;
}

/** Each photo's named people (#53), from the faces people_list gives them. */
export function peopleByPath(people: Person[]): Map<string, Person[]> {
  const out = new Map<string, Person[]>();
  for (const person of people) {
    if (!person.name) continue;
    for (const path of person.paths) {
      const list = out.get(path) ?? [];
      if (!list.includes(person)) list.push(person);
      out.set(path, list);
    }
  }
  return out;
}

/** A name in the details (#53), with its person if there is one to show. */
export interface NameInPhoto {
  name: string;
  person: Person | null;
}

/** The names set in the sidecar and those recognised, each once. */
export function namesInPhoto(set: string[], recognised: Person[]): NameInPhoto[] {
  const out: NameInPhoto[] = set.map((name) => ({ name, person: recognised.find((p) => p.name === name) ?? null }));
  for (const person of recognised) {
    if (person.name && !set.includes(person.name)) out.push({ name: person.name, person });
  }
  return out;
}
