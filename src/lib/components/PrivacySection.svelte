<script lang="ts">
  // Settings › Privacy: what may leave the Mac (the map, #29) and what is
  // worked out on it (faces, #28).
  import { t } from "$lib/i18n/index.svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { setSetting, settings } from "$lib/settings.svelte";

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
        checked={settings.faces}
        aria-describedby="privacy-faces-hint"
        onchange={(e) => void setFaces(e.currentTarget.checked)}
      />
    </li>
  </ul>
</section>
