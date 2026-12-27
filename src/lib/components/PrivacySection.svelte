<script lang="ts">
  // Settings › Privacy: what may leave the Mac (the map, #29; share
  // links from a Nextcloud, #117) and what is
  // worked out on it (faces, #28; what is in the photos, #84).
  import { onDestroy } from "svelte";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { formatNumber } from "$lib/format";
  import { setSetting, settings } from "$lib/settings.svelte";

  /** Photos looked at for what is in them, while the worker runs (#84). */
  let progress = $state({ done: 0, total: 0 });
  let unlisten: UnlistenFn | undefined;
  if (isTauri()) {
    void invoke<{ done: number; total: number }>("labels_status").then((s) => (progress = { done: s.done, total: s.total }));
    void listen<{ done: number; total: number }>("labels://progress", (e) => (progress = e.payload)).then((u) => (unlisten = u));
  }
  onDestroy(() => unlisten?.());

  /** The synced folders someone is signed in for (#117). */
  let accounts = $state<{ root: string; server: string; login: string }[]>([]);
  let leaving = $state<string | null>(null);
  let kept = $state(false);

  async function loadAccounts() {
    if (isTauri()) accounts = await invoke("nextcloud_accounts");
  }
  void loadAccounts();

  async function disconnect(root: string) {
    leaving = root;
    try {
      kept = !(await invoke<boolean>("nextcloud_disconnect", { root }));
    } finally {
      leaving = null;
      await loadAccounts();
    }
  }

  /** Off takes every label out of the cache; on looks at the photos again. */
  async function setLabels(on: boolean) {
    await setSetting("labels", on);
    if (isTauri()) await invoke("labels_enable", { on });
    if (!on) progress = { done: 0, total: 0 };
  }

  /** Off takes every face out of the cache; names in sidecars stay. */
  async function setFaces(on: boolean) {
    await setSetting("faces", on);
    if (isTauri()) await invoke("faces_enable", { on });
  }
</script>

<section class="pane" aria-labelledby="privacy-title">
  <h2 id="privacy-title">{t("privacy.title")}</h2>
  <p class="text-secondary">{t("privacy.intro")}</p>

  <ul class="rows">
    <li class="row">
      <div class="row__text">
        <label class="row__label" for="privacy-map">{t("privacy.map.label")}</label>
        <p class="row__hint" id="privacy-map-hint">{t("privacy.map.hint")}</p>
      </div>
      <input
        id="privacy-map"
        type="checkbox"
        class="switch"
        role="switch"
        checked={settings.mapAllowed}
        aria-describedby="privacy-map-hint"
        onchange={(e) => setSetting("mapAllowed", e.currentTarget.checked)}
      />
    </li>
    <li class="row">
      <div class="row__text">
        <label class="row__label" for="privacy-faces">{t("privacy.faces.label")}</label>
        <p class="row__hint" id="privacy-faces-hint">{t("privacy.faces.hint")}</p>
      </div>
      <input
        id="privacy-faces"
        type="checkbox"
        class="switch"
        role="switch"
        checked={settings.faces}
        aria-describedby="privacy-faces-hint"
        onchange={(e) => void setFaces(e.currentTarget.checked)}
      />
    </li>
    <li class="row">
      <div class="row__text">
        <label class="row__label" for="privacy-labels">{t("privacy.labels.label")}</label>
        <p class="row__hint" id="privacy-labels-hint">
          {t("privacy.labels.hint")}
          {#if settings.labels && progress.total > 0}
            <span class="progress" role="status">{t("privacy.labels.progress", { done: formatNumber(progress.done, i18n.locale), total: formatNumber(progress.total, i18n.locale) })}</span>
          {/if}
        </p>
      </div>
      <input
        id="privacy-labels"
        type="checkbox"
        class="switch"
        role="switch"
        checked={settings.labels}
        aria-describedby="privacy-labels-hint"
        onchange={(e) => void setLabels(e.currentTarget.checked)}
      />
    </li>
  </ul>

  {#if accounts.length > 0 || kept}
    <div class="rows-group">
      <h3 class="rows__title">{t("nextcloud.accounts")}</h3>
      <ul class="rows">
        {#each accounts as account (account.root)}
          <li class="row">
            <div class="row__text">
              <span class="row__label">{account.login}, {new URL(account.server).host}</span>
              <p class="row__hint">{account.root}</p>
            </div>
            <div class="row__actions">
              <button class="button" type="button" disabled={leaving !== null} onclick={() => void disconnect(account.root)}>
                {t("nextcloud.disconnect")}
              </button>
            </div>
          </li>
        {/each}
      </ul>
      <p class="rows__note" role="status">{kept ? t("nextcloud.kept") : t("nextcloud.accountsHint")}</p>
    </div>
  {/if}
</section>

<svelte:window onfocus={() => void loadAccounts()} />

<style>
  .progress {
    display: block;
    margin-top: var(--space-1);
  }
</style>
