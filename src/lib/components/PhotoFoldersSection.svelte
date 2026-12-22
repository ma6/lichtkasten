<script lang="ts">
  // Settings › Photo folders (#47): where your photos are. The timeline,
  // the map and the people show everything in them and below.
  import { onMount } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { t } from "$lib/i18n/index.svelte";
  import { addPhotoFolder, loadPhotoFolders, photoFolders, PHOTO_FOLDERS_EVENT } from "$lib/photo-folders.svelte";

  const folders = $derived(photoFolders.list ?? []);

  onMount(() => {
    void loadPhotoFolders();
    if (!isTauri()) return;
    const stop = listen(PHOTO_FOLDERS_EVENT, () => void loadPhotoFolders());
    return () => void stop.then((f) => f());
  });
</script>

<section class="pane" aria-labelledby="photos-title">
  <h2 id="photos-title">{t("photoFolders.title")}</h2>
  <p class="text-secondary">{t("photoFolders.intro")}</p>

  <div class="rows-group">
    {#if folders.length > 0}
      <ul class="rows">
        {#each folders as folder (folder.path)}
          <li class="row">
            <div class="row__text">
              <span class="row__label">{folder.label}</span>
              <p class="row__hint">
                {folder.available ? folder.path : t("photoFolders.unavailable", { path: folder.path })}
              </p>
            </div>
            <div class="row__actions">
              <button
                class="button"
                type="button"
                aria-label={t("photoFolders.removeNamed", { name: folder.label })}
                onclick={() => void invoke("remove_photo_folder", { path: folder.path })}
              >
                {t("photoFolders.remove")}
              </button>
            </div>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="rows__note">{t("photoFolders.none")}</p>
    {/if}
    <div>
      <button class="button" type="button" onclick={() => void addPhotoFolder()}>{t("photoFolders.add")}</button>
    </div>
  </div>
</section>
