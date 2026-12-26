<script module lang="ts">
  /** Where the list was scrolled, to come back there (#97). */
  let lastTop = 0;

  export interface FaceRef {
    path: string;
    idx: number | null;
    x: number;
    y: number;
    w: number;
    h: number;
  }

  export interface Person {
    id: string;
    name: string | null;
    cover: FaceRef;
    faces: FaceRef[];
    paths: string[];
    /** For a named person: how many unnamed groups may be them too (#49). */
    suggested: number;
    /** Hidden from the overview (#52). */
    hidden: boolean;
  }
</script>

<script lang="ts">
  // People (#28): round faces of the people in the photo folders (#47), named
  // ones first. Off until "Recognise Faces"; then a worker in Rust looks
  // in the background (faces/mod.rs). A click shows a person's photos;
  // dragging a person onto another merges them. ⌘-click picks several to
  // merge at once; "Is this also …?" offers groups like a named one (#49).
  import { onMount, tick, untrack } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { anchorOf, popup } from "$lib/contextmenu";
  import { setSetting, settings } from "$lib/settings.svelte";
  import { hasPhotoFolders, PHOTO_FOLDERS_EVENT } from "$lib/photo-folders.svelte";
  import FaceThumb from "./FaceThumb.svelte";
  import ViewHead from "./ViewHead.svelte";
  import NoPhotoFolders from "./NoPhotoFolders.svelte";
  import SuggestionsDialog from "./SuggestionsDialog.svelte";

  interface Props {
    onopen: (person: Person) => void;
    /** Gives the faces a name; resolves when the sidecars are written. */
    onname: (faces: FaceRef[], name: string) => Promise<void>;
    /** The way back (#97), if there is one, and where to. */
    onback?: () => void;
    backTo?: string;
  }

  let { onopen, onname, onback, backTo }: Props = $props();

  let root = $state<HTMLElement>();

  const FACE = 96;
  /** People are read again at most this often while the worker finds faces. */
  const RELOAD_MS = 2000;

  let people = $state<Person[] | null>(null);
  let progress = $state({ done: 0, total: 0 });
  let naming = $state<string | null>(null);
  /** People picked with ⌘-click, by id. */
  let chosen = $state<string[]>([]);
  /** The person whose suggestions are open. */
  let suggesting = $state<string | null>(null);
  /** Whether the hidden people show below the others (#52). */
  let showHidden = $state(false);
  const shown = $derived((people ?? []).filter((p) => !p.hidden));
  const hiddenPeople = $derived((people ?? []).filter((p) => p.hidden));
  /** Every name there is, for the name field. */
  const names = $derived((people ?? []).flatMap((p) => (p.name ? [p.name] : [])));

  async function load() {
    if (!isTauri() || !settings.faces) {
      people = [];
      return;
    }
    const first = people === null;
    people = await invoke<Person[]>("people_list");
    if (first && lastTop > 0) void tick().then(() => root?.scrollTo({ top: lastTop }));
    const ids = new Set(people.map((p) => p.id));
    chosen = chosen.filter((id) => ids.has(id));
  }

  function toggleChosen(person: Person) {
    chosen = chosen.includes(person.id) ? chosen.filter((id) => id !== person.id) : [...chosen, person.id];
  }

  /** The chosen people, in the order shown. */
  function chosenPeople(): Person[] {
    return (people ?? []).filter((p) => chosen.includes(p.id));
  }

  let timer: ReturnType<typeof setTimeout> | undefined;
  function loadSoon() {
    if (timer !== undefined) return;
    timer = setTimeout(() => {
      timer = undefined;
      void load();
    }, RELOAD_MS);
  }

  onMount(() => {
    if (!isTauri()) return;
    void invoke<{ enabled: boolean; done: number; total: number }>("faces_status").then((s) => {
      progress = { done: s.done, total: s.total };
    });
    const stops = [
      listen<{ done: number; total: number }>("faces://progress", (e) => (progress = e.payload)),
      listen("faces://changed", loadSoon),
      listen(PHOTO_FOLDERS_EVENT, loadSoon),
    ];
    return () => {
      clearTimeout(timer);
      for (const stop of stops) void stop.then((f) => f());
    };
  });

  // Switched on or off (here or in the settings).
  $effect(() => {
    void settings.faces;
    // Untracked: it reads the list it writes, and would start itself again (#100).
    untrack(() => void load());
  });

  async function enable() {
    await setSetting("faces", true);
    if (isTauri()) await invoke("faces_enable", { on: true });
  }

  function label(person: Person): string {
    return person.name ?? t("people.unnamed");
  }

  async function commitName(person: Person, value: string) {
    naming = null;
    const name = value.trim();
    if (name === "" || name === person.name) return;
    await onname(person.faces, name);
    await load();
  }

  function onmenu(event: MouseEvent, person: Person) {
    event.preventDefault();
    const anchor = anchorOf(event, event.currentTarget as Element);
    if (chosen.length >= 2 && chosen.includes(person.id)) {
      const several = chosenPeople();
      const n = formatNumber(several.length, i18n.locale);
      const allHidden = several.every((p) => p.hidden);
      void popup(
        [
          { text: t("people.mergeChosen", { count: several.length, n }), action: () => mergeAll(several) },
          {
            text: allHidden ? t("people.unhideChosen", { n }) : t("people.hideChosen", { n }),
            action: () => void hide(several, !allHidden),
          },
        ],
        anchor,
      );
      return;
    }
    void popup(
      [
        { text: t("people.show"), action: () => onopen(person) },
        { text: person.name ? t("people.rename") : t("people.name"), action: () => (naming = person.id) },
        ...(person.name && !person.hidden
          ? [{ text: t("people.suggestMenu", { name: person.name }), action: () => (suggesting = person.name) }]
          : []),
        { text: person.hidden ? t("people.unhide") : t("people.hide"), action: () => void hide([person], !person.hidden) },
      ],
      anchor,
    );
  }

  /** Hides people from the overview or shows them again (#52). */
  async function hide(list: Person[], on: boolean) {
    if (!isTauri()) return;
    chosen = [];
    await invoke("hide_people", { ids: list.map((p) => p.id), hide: on });
    await load();
  }

  /** Several people into one: the biggest named one keeps its name; without a name, the first asks for one. */
  function mergeAll(several: Person[]) {
    const into = several.filter((p) => p.name).sort((a, b) => b.paths.length - a.paths.length)[0] ?? several[0];
    mergeWith = several.filter((p) => p.id !== into.id);
    naming = into.id;
  }

  // --- Merging by dragging -------------------------------------------------

  let drag = $state<{ from: Person; x: number; y: number; moved: boolean } | null>(null);
  let over = $state<string | null>(null);

  function personAt(event: PointerEvent): Person | undefined {
    const id = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>("[data-person]")?.dataset.person;
    return people?.find((p) => p.id === id);
  }

  function onpointerdown(event: PointerEvent, person: Person) {
    if (event.button !== 0) return;
    drag = { from: person, x: event.clientX, y: event.clientY, moved: false };
  }

  function onpointermove(event: PointerEvent) {
    if (!drag) return;
    if (!drag.moved && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) > 6) {
      drag.moved = true;
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    }
    if (drag.moved) {
      drag.x = event.clientX;
      drag.y = event.clientY;
      const target = personAt(event);
      over = target && target.id !== drag.from.id ? target.id : null;
    }
  }

  /** A drag ends with a click on the same person; that click opens nothing. */
  let dragged = false;

  async function onpointerup(event: PointerEvent) {
    const current = drag;
    drag = null;
    over = null;
    if (!current?.moved) return;
    dragged = true;
    setTimeout(() => (dragged = false), 0);
    const target = personAt(event);
    if (!target || target.id === current.from.id) return;
    // Dragging one of the chosen takes them all along.
    const from = chosen.includes(current.from.id) ? chosenPeople().filter((p) => p.id !== target.id) : [current.from];
    await merge(from, target);
  }

  /** The name a merge keeps: the target's, else a dragged one's, else a new one. */
  async function merge(from: Person[], into: Person) {
    const name = into.name ?? from.find((p) => p.name)?.name;
    if (name) {
      await onname([...from.flatMap((p) => p.faces), ...into.faces], name);
      chosen = [];
      await load();
      return;
    }
    // No name: name the target, with all.
    naming = into.id;
    mergeWith = from;
  }

  /** The people whose faces join the one being named after a merge. */
  let mergeWith: Person[] = [];

  async function commitNaming(person: Person, value: string) {
    const extra = mergeWith;
    mergeWith = [];
    if (extra.length > 0 && value.trim() !== "") {
      naming = null;
      chosen = [];
      await onname([...extra.flatMap((p) => p.faces), ...person.faces], value.trim());
      await load();
      return;
    }
    await commitName(person, value);
  }

  function focusField(input: HTMLInputElement) {
    input.focus();
    input.select();
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && chosen.length > 0 && naming === null && suggesting === null) chosen = [];
  }}
/>

<section class="view" aria-label={t("people.title")}>
  <ViewHead
    title={t("people.title")}
    subtitle={settings.faces && progress.total > 0
      ? t("people.searching", {
          done: formatNumber(progress.done, i18n.locale),
          total: formatNumber(progress.total, i18n.locale),
        })
      : ""}
    {onback}
    {backTo}
  />
  <div
    class="people-view"
    bind:this={root}
    onscroll={() => {
      if (people !== null) lastTop = root?.scrollTop ?? 0;
    }}
  >
  {#if !settings.faces}
    <div class="intro">
      <p>{t("people.intro")}</p>
      <p class="text-secondary">{t("people.honest")}</p>
      <button class="button button--primary" type="button" onclick={() => void enable()}>{t("people.enable")}</button>
    </div>
  {:else if !hasPhotoFolders()}
    <NoPhotoFolders message={t("people.noFolders")} />
  {:else if people !== null && people.length === 0}
    <p class="intro text-secondary">{t("people.none")}</p>
  {:else if people !== null}
    <p class="text-secondary hint">{t("people.mergeHint")}</p>
    <datalist id="people-names">
      {#each names as name (name)}
        <option value={name}></option>
      {/each}
    </datalist>
    <ul class="grid" aria-label={t("people.label")}>
      {#each shown as person (person.id)}
        <li>{@render entry(person)}</li>
      {/each}
    </ul>
    {#if hiddenPeople.length > 0}
      <button class="link more" type="button" aria-expanded={showHidden} onclick={() => (showHidden = !showHidden)}>
        {showHidden
          ? t("people.hideHidden")
          : t("people.showHidden", { count: hiddenPeople.length, n: formatNumber(hiddenPeople.length, i18n.locale) })}
      </button>
      {#if showHidden}
        <ul class="grid hidden-people" aria-label={t("people.hiddenLabel")}>
          {#each hiddenPeople as person (person.id)}
            <li>{@render entry(person)}</li>
          {/each}
        </ul>
      {/if}
    {/if}
  {/if}
  </div>
</section>

{#snippet entry(person: Person)}
  {#if naming === person.id}
    <div class="person">
      <FaceThumb {...person.cover} size={FACE} />
      <input
        class="field"
        type="text"
        value={person.name ?? ""}
        aria-label={t("people.nameLabel")}
        placeholder={t("people.nameLabel")}
        spellcheck="false"
        autocomplete="off"
        list="people-names"
        {@attach focusField}
        onkeydown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter") void commitNaming(person, e.currentTarget.value);
          else if (e.key === "Escape") {
            naming = null;
            mergeWith = [];
          }
        }}
        onblur={(e) => void commitNaming(person, e.currentTarget.value)}
      />
    </div>
  {:else}
    <button
      type="button"
      class={[
        "person",
        {
          over: over === person.id,
          chosen: chosen.includes(person.id),
          dragging: drag?.moved && (drag.from.id === person.id || (chosen.includes(drag.from.id) && chosen.includes(person.id))),
        },
      ]}
      data-person={person.id}
      aria-pressed={chosen.length > 0 ? chosen.includes(person.id) : undefined}
      onclick={(e) => {
        if (dragged) return;
        if (e.metaKey) toggleChosen(person);
        else onopen(person);
      }}
      oncontextmenu={(e) => onmenu(e, person)}
      onpointerdown={(e) => onpointerdown(e, person)}
      {onpointermove}
      onpointerup={(e) => void onpointerup(e)}
      onpointercancel={() => {
        drag = null;
        over = null;
      }}
    >
      <FaceThumb {...person.cover} size={FACE} />
      <span class={["name", { "text-secondary": !person.name }]}>{label(person)}</span>
      <span class="count text-secondary">
        {t("people.photos", { count: person.paths.length, n: formatNumber(person.paths.length, i18n.locale) })}
      </span>
    </button>
    {#if !person.name}
      <button class="link" type="button" onclick={() => (naming = person.id)}>{t("people.name")}</button>
    {:else if person.suggested > 0}
      <button class="link" type="button" onclick={() => (suggesting = person.name)}>
        {t("people.suggested", { count: person.suggested, n: formatNumber(person.suggested, i18n.locale) })}
      </button>
    {/if}
  {/if}
{/snippet}

{#if suggesting !== null}
  <SuggestionsDialog
    name={suggesting}
    {onname}
    onclose={() => {
      suggesting = null;
      void load();
    }}
  />
{/if}

{#if drag?.moved}
  <div class="drag-ghost" style:transform="translate({drag.x + 12}px, {drag.y + 12}px)" aria-hidden="true">
    {label(drag.from)}
  </div>
{/if}

<style>
  .view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .people-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4) var(--space-6);
    overflow-y: auto;
  }

  .hint {
    margin: 0;
  }

  .intro {
    display: grid;
    justify-items: start;
    gap: var(--space-2);
    max-width: 36rem;
  }

  .intro p {
    margin: 0;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(128px, 1fr));
    gap: var(--space-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    justify-items: center;
    gap: var(--space-1);
  }

  .person {
    display: grid;
    justify-items: center;
    gap: var(--space-1);
    width: 100%;
    padding: var(--space-2);
    font: inherit;
    color: var(--text);
    background: none;
    border: 0;
    border-radius: var(--radius);
    cursor: default;
    touch-action: none;
  }

  .person:focus-visible,
  .person.over {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: -1px;
  }

  .person.over,
  .person.chosen {
    background: var(--selection);
  }

  .person.dragging {
    opacity: 0.5;
  }

  .name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: var(--font-weight-semibold);
  }

  .count {
    font-size: var(--font-size-sm);
  }

  .field {
    width: 100%;
    min-height: 26px;
    padding: 0 var(--space-2);
    font: inherit;
    text-align: center;
    color: var(--text);
    background: var(--surface-raised);
    border: var(--border-width) solid var(--accent);
    border-radius: var(--radius);
    outline: none;
  }

  .more {
    display: block;
    margin: var(--space-5) 0 var(--space-3);
  }

  .hidden-people .person {
    opacity: 0.55;
  }

  .link {
    padding: 0;
    font: inherit;
    font-size: var(--font-size-sm);
    color: var(--accent-ink);
    background: none;
    border: 0;
    cursor: default;
  }

  .drag-ghost {
    position: fixed;
    top: 0;
    left: 0;
    z-index: 10;
    max-width: 240px;
    padding: var(--space-1) var(--space-2);
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--accent-text);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
  }
</style>
