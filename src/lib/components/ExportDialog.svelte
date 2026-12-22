<script lang="ts">
  // "Export…" (#25): size, format, quality, location and target folder for
  // new files of the photos. The choice is remembered for the next time.
  import { untrack } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber, formatPercent } from "$lib/format";
  import { EXPORT_FORMATS, type ExportChoice } from "$lib/settings.svelte";

  interface Props {
    /** How many photos will be exported. */
    count: number;
    initial: ExportChoice;
    onexport: (choice: ExportChoice) => void;
    oncancel: () => void;
  }

  let { count, initial, onexport, oncancel }: Props = $props();

  const SIZES = [1024, 2048, 4096] as const;

  let choice = $state<ExportChoice>(untrack(() => ({ ...initial })));
  /** "original", one of SIZES as text, or "custom". */
  let sizeMode = $state(
    untrack(() =>
      initial.longEdge === null ? "original" : (SIZES as readonly number[]).includes(initial.longEdge) ? String(initial.longEdge) : "custom",
    ),
  );
  let custom = $state(untrack(() => initial.longEdge ?? 3000));
  let dialog = $state<HTMLDialogElement>();

  const lossy = $derived(choice.format !== "png");
  const longEdge = $derived(
    sizeMode === "original" ? null : sizeMode === "custom" ? Math.round(Math.min(50000, Math.max(16, custom || 0))) : Number(sizeMode),
  );
  const targetName = $derived(choice.target ? (choice.target.split("/").filter(Boolean).pop() ?? choice.target) : null);

  $effect(() => {
    dialog?.showModal();
  });

  async function chooseTarget() {
    if (!isTauri()) return;
    const picked = await invoke<string | null>("choose_target_folder", {
      title: t("export.chooseTitle"),
      start: choice.target,
    });
    if (picked) choice.target = picked;
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!choice.target) return;
    onexport({ ...choice, longEdge });
  }
</script>

<dialog
  class="export"
  bind:this={dialog}
  aria-labelledby="export-title"
  oncancel={(e) => {
    e.preventDefault();
    oncancel();
  }}
>
  <form onsubmit={submit}>
    <h2 id="export-title">{t("export.title", { count, n: formatNumber(count, i18n.locale) })}</h2>

    <label class="field">
      <span class="field__label">{t("export.size")}</span>
      <select bind:value={sizeMode}>
        <option value="original">{t("export.sizeOriginal")}</option>
        {#each SIZES as size (size)}
          <option value={String(size)}>{t("export.sizeEdge", { n: formatNumber(size, i18n.locale) })}</option>
        {/each}
        <option value="custom">{t("export.sizeCustom")}</option>
      </select>
    </label>
    {#if sizeMode === "custom"}
      <label class="field">
        <span class="field__label">{t("export.customEdge")}</span>
        <input type="number" min="16" max="50000" step="1" bind:value={custom} />
      </label>
    {/if}

    <fieldset class="field">
      <legend class="field__label">{t("export.format")}</legend>
      <div class="segmented">
        {#each EXPORT_FORMATS as format (format)}
          <label><input type="radio" name="format" value={format} bind:group={choice.format} />{format.toUpperCase()}</label>
        {/each}
      </div>
      <span class="field__hint">{t(`export.formatHint.${choice.format}`)}</span>
    </fieldset>

    {#if lossy}
      <label class="field">
        <span class="field__label row">{t("export.quality")}<output>{formatPercent(choice.quality / 100, i18n.locale)}</output></span>
        <input type="range" min="40" max="100" step="1" bind:value={choice.quality} />
      </label>
    {/if}

    <label class="check">
      <input type="checkbox" bind:checked={choice.stripLocation} />
      <span>
        {t("export.stripLocation")}
        <span class="field__hint">{t("export.stripLocationHint")}</span>
      </span>
    </label>

    <div class="field">
      <span class="field__label">{t("export.target")}</span>
      <div class="target">
        <span class={["path", { "text-secondary": !targetName }]} title={choice.target ?? ""}>{targetName ?? t("export.noTarget")}</span>
        <button class="button" type="button" onclick={chooseTarget}>{t("export.chooseTarget")}</button>
      </div>
    </div>

    <div class="buttons">
      <button class="button" type="button" onclick={oncancel}>{t("export.cancel")}</button>
      <button class="button button--primary" type="submit" disabled={!choice.target}>
        {t("export.run", { count, n: formatNumber(count, i18n.locale) })}
      </button>
    </div>
  </form>
</dialog>

<style>
  .export {
    width: min(420px, calc(100vw - 2 * var(--space-6)));
    padding: var(--space-5);
    border: var(--border-width) solid var(--separator);
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
  }

  .export::backdrop {
    background: color-mix(in srgb, var(--window) 50%, transparent);
  }

  form {
    display: grid;
    gap: var(--space-4);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-lg);
    font-weight: var(--font-weight-semibold);
  }

  .row {
    display: flex;
    justify-content: space-between;
  }

  output {
    color: var(--text-secondary);
    font-weight: var(--font-weight-regular);
    font-variant-numeric: tabular-nums;
  }

  input[type="range"] {
    width: 100%;
    accent-color: var(--accent);
  }

  input[type="number"] {
    min-height: var(--control-height);
    padding: 0 var(--space-3);
    font: inherit;
    color: var(--text);
    background: var(--surface-raised);
    border: var(--border-width) solid var(--border-control);
    border-radius: var(--radius);
  }

  .check {
    display: flex;
    gap: var(--space-2);
    align-items: start;
  }

  .check input {
    margin-top: 3px;
    accent-color: var(--accent);
  }

  .check .field__hint {
    display: block;
  }

  .target {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .buttons {
    display: flex;
    justify-content: end;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .button:disabled {
    opacity: 0.5;
  }
</style>
