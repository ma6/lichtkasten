<script lang="ts">
  // "Back" at the top left of every screen (#97); the tooltip says where to.
  import { t } from "$lib/i18n/index.svelte";

  interface Props {
    onback: () => void;
    /** What "Back" leads to, if it has a name. */
    to?: string;
  }

  let { onback, to = "" }: Props = $props();
</script>

<button class="button" type="button" title={to ? t("view.backTo", { name: to }) : undefined} onclick={onback}>
  <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10 3 5 8l5 5" fill="none" stroke="currentColor" stroke-width="1.6" /></svg>
  {t("view.back")}
</button>

<style>
  .button {
    justify-self: start;
    align-self: start;
  }

  svg {
    width: 12px;
    height: 12px;
    vertical-align: -1px;
  }
</style>
