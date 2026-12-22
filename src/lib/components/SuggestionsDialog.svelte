<script lang="ts">
  // "Is this also …?" (#49): unnamed groups that look like a named person,
  // nearest first, each with Yes and No. Yes names the group in the
  // sidecars; No remembers it in the cache, so it is not suggested again.
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import FaceThumb from "./FaceThumb.svelte";
  import type { FaceRef, Person } from "./PeopleView.svelte";

  interface Props {
    name: string;
    onname: (faces: FaceRef[], name: string) => Promise<void>;
    onclose: () => void;
  }

  let { name, onname, onclose }: Props = $props();

  const FACE = 72;
  let dialog = $state<HTMLDialogElement>();
  let list = $state<Person[] | null>(null);
  let busy = $state<string | null>(null);

  $effect(() => {
    dialog?.showModal();
  });

  async function load() {
    list = isTauri() ? await invoke<Person[]>("person_suggestions", { name }) : [];
  }
  void load();

  async function answer(group: Person, yes: boolean) {
    busy = group.id;
    try {
      if (yes) await onname(group.faces, name);
      else if (isTauri()) await invoke("reject_faces", { faces: group.faces, person: name });
      list = (list ?? []).filter((p) => p.id !== group.id);
      // Answered all shown: there may be more; if not, done.
      if (list.length === 0) {
        await load();
        if (list.length === 0) onclose();
      }
    } finally {
      busy = null;
    }
  }
</script>

<dialog
  class="suggestions"
  bind:this={dialog}
  aria-labelledby="suggestions-title"
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <h2 id="suggestions-title">{t("people.suggestTitle", { name })}</h2>
  {#if list === null}
    <p class="text-secondary">{t("people.suggestLoading")}</p>
  {:else if list.length === 0}
    <p class="text-secondary">{t("people.suggestNone", { name })}</p>
  {:else}
    <p class="text-secondary">{t("people.suggestHint", { name })}</p>
    <ul>
      {#each list as group (group.id)}
        <li>
          <FaceThumb {...group.cover} size={FACE} />
          <span class="count text-secondary">
            {t("people.photos", { count: group.paths.length, n: formatNumber(group.paths.length, i18n.locale) })}
          </span>
          <div class="answers">
            <button class="button" type="button" disabled={busy !== null} onclick={() => void answer(group, true)}>
              {t("people.yes")}
            </button>
            <button class="button" type="button" disabled={busy !== null} onclick={() => void answer(group, false)}>
              {t("people.no")}
            </button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="actions">
    <button class="button button--primary" type="button" onclick={onclose}>{t("people.suggestDone")}</button>
  </div>
</dialog>

<style>
  .suggestions {
    width: min(720px, calc(100vw - 2 * var(--space-6)));
    max-height: calc(100vh - 2 * var(--space-6));
    padding: var(--space-5);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
  }

  .suggestions::backdrop {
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

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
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

  .count {
    font-size: var(--font-size-sm);
  }

  .answers {
    display: flex;
    gap: var(--space-1);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    margin-top: var(--space-4);
  }
</style>
