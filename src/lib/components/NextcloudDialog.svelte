<script lang="ts">
  // The first "Copy Share Link" in a synced folder (#117): which server, then
  // Nextcloud's own sign-in in the browser. Lichtkasten never sees the
  // password, only the app password the server makes for it.
  import { invoke } from "@tauri-apps/api/core";
  import { onDestroy } from "svelte";
  import { t } from "$lib/i18n/index.svelte";
  import { errorKey } from "$lib/nextcloud.svelte";

  interface Props {
    /** The photo or folder the link is for. */
    path: string;
    /** The address the folder tells, or "". */
    guess: string;
    /** Signed in: the link can be made. */
    onconnected: () => void;
    oncancel: () => void;
  }

  let { path, guess, onconnected, oncancel }: Props = $props();

  let dialog = $state<HTMLDialogElement>();
  // svelte-ignore state_referenced_locally
  let server = $state(guess);
  let waiting = $state(false);
  let problem = $state<string | null>(null);
  let closed = false;

  $effect(() => {
    dialog?.showModal();
  });

  onDestroy(() => {
    closed = true;
    if (waiting) void invoke("nextcloud_cancel");
  });

  async function connect(event: SubmitEvent) {
    event.preventDefault();
    if (waiting || server.trim() === "") return;
    problem = null;
    waiting = true;
    try {
      await invoke("nextcloud_connect", { path, server });
      waiting = false;
      if (!closed) onconnected();
    } catch (error) {
      waiting = false;
      if (error !== "cancelled") problem = t(errorKey(error));
    }
  }
</script>

<dialog
  class="nextcloud"
  bind:this={dialog}
  aria-labelledby="nextcloud-title"
  oncancel={(e) => {
    e.preventDefault();
    oncancel();
  }}
>
  <form onsubmit={connect}>
    <h2 id="nextcloud-title">{t("nextcloud.title")}</h2>
    <p class="text-secondary">{t("nextcloud.intro")}</p>
    <label for="nextcloud-server">{t("nextcloud.server")}</label>
    <input
      id="nextcloud-server"
      type="text"
      inputmode="url"
      bind:value={server}
      placeholder="cloud.example.com"
      spellcheck="false"
      autocomplete="off"
      autocapitalize="off"
      disabled={waiting}
    />
    <p class="status" role="status">{waiting ? t("nextcloud.waiting") : (problem ?? "")}</p>
    <div class="actions">
      <button class="button" type="button" onclick={oncancel}>{t("nextcloud.cancel")}</button>
      <button class="button button--primary" type="submit" disabled={waiting || server.trim() === ""}>{t("nextcloud.connect")}</button>
    </div>
  </form>
</dialog>

<style>
  .nextcloud {
    width: min(460px, calc(100vw - 2 * var(--space-6)));
    padding: var(--space-5);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
  }

  .nextcloud::backdrop {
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

  label {
    display: block;
    margin-bottom: var(--space-1);
  }

  input {
    box-sizing: border-box;
    width: 100%;
    height: var(--control-height);
    padding: 0 var(--space-2);
    font: inherit;
    color: var(--text);
    background: var(--surface-sunken);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius);
  }

  input:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
  }

  .status {
    min-height: 1.4em;
    margin: var(--space-3) 0 0;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }
</style>
