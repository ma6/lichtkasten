<script lang="ts">
  // What an overview shows while there is nothing in the photo folders (#47):
  // the reason and the two ways to change it.
  import { t } from "$lib/i18n/index.svelte";
  import { addPhotoFolder, showPhotoFolders } from "$lib/photo-folders.svelte";

  interface Props {
    /** The sentence that says what is missing. */
    message: string;
  }

  let { message }: Props = $props();
</script>

<div class="no-folders">
  <p class="text-secondary">{message}</p>
  <div class="actions">
    <button class="button button--primary" type="button" onclick={() => void addPhotoFolder()}>
      {t("photoFolders.add")}
    </button>
    <button class="button" type="button" onclick={showPhotoFolders}>{t("photoFolders.show")}</button>
  </div>
</div>

<style>
  .no-folders {
    display: grid;
    justify-items: center;
    gap: var(--space-3);
    padding: var(--space-6) var(--space-4);
    text-align: center;
  }

  .no-folders p {
    max-width: 32rem;
    margin: 0;
  }

  .actions {
    display: flex;
    gap: var(--space-2);
  }
</style>
