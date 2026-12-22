<script lang="ts">
  // "Who is in these photos?" (#51): the faces of the chosen photos in
  // groups of alike ones, each with a name field. A click on a face leaves
  // it out of its group. Photos not looked at yet are looked at first.
  import { onMount } from "svelte";
  import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import FaceThumb from "./FaceThumb.svelte";
  import type { Person } from "./PeopleView.svelte";
  import { changesOf, faceKey, type NameChange, type PhotoFace, type PhotoGroup } from "$lib/people";

  interface Props {
    paths: string[];
    onsave: (changes: NameChange[]) => Promise<void>;
    onclose: () => void;
  }

  let { paths, onsave, onclose }: Props = $props();

  const FACE = 56;
  let dialog = $state<HTMLDialogElement>();
  let groups = $state<PhotoGroup[] | null>(null);
  let values = $state<string[]>([]);
  /** Faces left out of their group, by faceKey. */
  let left = $state(new Set<string>());
  let names = $state<string[]>([]);
  let progress = $state({ done: 0, total: 0 });
  /** The group the pointer or focus is on, for the frame in the photo. */
  let hovered = $state<number | null>(null);
  let busy = $state(false);

  const one = $derived(paths.length === 1 ? paths[0] : null);

  $effect(() => {
    dialog?.showModal();
  });

  onMount(() => {
    if (!isTauri()) {
      groups = [];
      return;
    }
    const stop = listen<{ done: number; total: number }>("faces://looking", (e) => (progress = e.payload));
    void invoke<Person[]>("people_list").then((people) => {
      names = people.flatMap((p) => (p.name ? [p.name] : []));
    });
    void invoke<PhotoGroup[]>("faces_of_photos", { paths }).then((found) => {
      values = found.map((g) => g.name ?? "");
      groups = found;
    });
    return () => void stop.then((f) => f());
  });

  function toggle(face: PhotoFace) {
    const key = faceKey(face);
    const next = new Set(left);
    if (!next.delete(key)) next.add(key);
    left = next;
  }

  async function save() {
    if (!groups) return;
    const changes = changesOf(groups, values, left);
    if (changes.length === 0) {
      onclose();
      return;
    }
    busy = true;
    try {
      await onsave(changes);
    } finally {
      busy = false;
    }
  }

  const n = (v: number) => formatNumber(v, i18n.locale);
</script>

<dialog
  class="name-people"
  bind:this={dialog}
  aria-labelledby="name-people-title"
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <h2 id="name-people-title">{one ? t("people.markTitleOne") : t("people.markTitle")}</h2>
  {#if groups === null}
    <p class="text-secondary">
      {progress.total > 0 ? t("people.markSearching", { done: n(progress.done), total: n(progress.total) }) : t("people.suggestLoading")}
    </p>
  {:else if groups.length === 0}
    <p class="text-secondary">{one ? t("people.markNoneOne") : t("people.markNone")}</p>
  {:else}
    {#if one}
      <div class="photo">
        <img src={isTauri() ? `${convertFileSrc(one, "lk-thumb")}?s=640` : ""} alt="" draggable="false" />
        {#each groups as group, g (g)}
          {#each group.faces as face (faceKey(face))}
            <span
              class={["frame", { "frame--on": hovered === g, "frame--out": left.has(faceKey(face)) }]}
              style:left="{face.x * 100}%"
              style:top="{face.y * 100}%"
              style:width="{face.w * 100}%"
              style:height="{face.h * 100}%"
            ></span>
          {/each}
        {/each}
      </div>
    {/if}
    <p class="text-secondary">{t("people.markHint")}</p>
    <ul>
      {#each groups as group, g (g)}
        <li onpointerenter={() => (hovered = g)} onpointerleave={() => (hovered = null)} onfocusin={() => (hovered = g)}>
          <div class="faces">
            {#each group.faces as face (faceKey(face))}
              <button
                type="button"
                class={["face", { "face--out": left.has(faceKey(face)) }]}
                aria-pressed={!left.has(faceKey(face))}
                aria-label={left.has(faceKey(face)) ? t("people.markTakeIn") : t("people.markLeaveOut")}
                title={left.has(faceKey(face)) ? t("people.markTakeIn") : t("people.markLeaveOut")}
                onclick={() => toggle(face)}
              >
                <FaceThumb {...face} size={FACE} />
              </button>
            {/each}
          </div>
          <div class="name">
            <input
              class="field"
              type="text"
              list="mark-names"
              bind:value={values[g]}
              placeholder={t("people.nameLabel")}
              aria-label={t("people.nameLabel")}
              onkeydown={(e) => {
                if (e.key === "Enter") void save();
              }}
            />
            {#if group.suggestion && (values[g] ?? "").trim() === ""}
              <button class="link" type="button" onclick={() => (values[g] = group.suggestion ?? "")}>
                {t("people.markSuggest", { name: group.suggestion })}
              </button>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
    <datalist id="mark-names">
      {#each names as name (name)}
        <option value={name}></option>
      {/each}
    </datalist>
  {/if}
  <div class="actions">
    <button class="button" type="button" onclick={onclose}>{t("people.markCancel")}</button>
    <button class="button button--primary" type="button" disabled={busy || groups === null} onclick={() => void save()}>
      {t("people.suggestDone")}
    </button>
  </div>
</dialog>

<style>
  .name-people {
    width: min(720px, calc(100vw - 2 * var(--space-6)));
    max-height: calc(100vh - 2 * var(--space-6));
    padding: var(--space-5);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
  }

  .name-people::backdrop {
    background: color-mix(in srgb, var(--window) 50%, transparent);
  }

  h2 {
    margin: 0 0 var(--space-2);
    font-size: var(--font-size-lg);
    font-weight: var(--font-weight-semibold);
  }

  p {
    margin: 0 0 var(--space-3);
  }

  .photo {
    position: relative;
    width: fit-content;
    margin: 0 auto var(--space-3);
  }

  .photo img {
    display: block;
    max-width: 100%;
    max-height: 40vh;
    border-radius: var(--radius);
  }

  .frame {
    position: absolute;
    border: 2px solid color-mix(in srgb, var(--accent-text) 70%, transparent);
    border-radius: var(--radius-sm);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--window) 40%, transparent);
    pointer-events: none;
  }

  .frame--on {
    border-color: var(--accent);
  }

  .frame--out {
    border-style: dashed;
    opacity: 0.5;
  }

  ul {
    display: grid;
    gap: var(--space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: 1fr minmax(160px, 220px);
    align-items: center;
    gap: var(--space-3);
  }

  .faces {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .face {
    padding: 0;
    border: none;
    border-radius: 50%;
    background: none;
    cursor: pointer;
  }

  .face:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  .face--out {
    opacity: 0.35;
    filter: grayscale(1);
  }

  .name {
    display: grid;
    justify-items: start;
    gap: var(--space-1);
  }

  .name .field {
    width: 100%;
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

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }
</style>
