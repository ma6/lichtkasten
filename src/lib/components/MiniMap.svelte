<script lang="ts">
  // The small map in the details (#48): where the photo was taken. Like the
  // big map (#29) it loads nothing before "Load Map"; the tiles around the
  // place tell OpenFreeMap roughly where the photo was taken, which the
  // consent text says. A click opens the big map there.
  import { onDestroy } from "svelte";
  import type { GeoJSONSource, Map as MapLibre } from "maplibre-gl";
  import "maplibre-gl/dist/maplibre-gl.css";
  import { t } from "$lib/i18n/index.svelte";
  import { setSetting, settings } from "$lib/settings.svelte";
  import { PLACE_ZOOM, STYLE_URL, tokenColour } from "$lib/map/style";

  interface Props {
    lat: number;
    lon: number;
    /** A click: the big map at this place. */
    onopen?: () => void;
  }

  let { lat, lon, onopen }: Props = $props();

  let container = $state<HTMLDivElement>();
  let failed = $state(false);
  let map: MapLibre | null = null;
  let ready = false;

  function point(lon: number, lat: number) {
    return {
      type: "FeatureCollection" as const,
      features: [{ type: "Feature" as const, properties: {}, geometry: { type: "Point" as const, coordinates: [lon, lat] } }],
    };
  }

  async function start(element: HTMLDivElement) {
    const maplibre = (await import("maplibre-gl")).default;
    if (map || !element.isConnected) return;
    const accent = tokenColour("--accent");
    const ring = tokenColour("--accent-text");
    map = new maplibre.Map({
      container: element,
      style: STYLE_URL,
      center: [lon, lat],
      zoom: PLACE_ZOOM,
      interactive: false,
      // MapLibre's credits open over half the small map; a quiet line
      // below says the same (OSM's licence asks for it to be visible).
      attributionControl: false,
    });
    map.on("error", () => {
      if (!ready) failed = true;
    });
    map.on("load", () => {
      ready = true;
      failed = false;
      map?.addSource("place", { type: "geojson", data: point(lon, lat) });
      map?.addLayer({
        id: "place",
        type: "circle",
        source: "place",
        paint: { "circle-color": accent, "circle-radius": 6, "circle-stroke-color": ring, "circle-stroke-width": 2 },
      });
    });
  }

  // Starts once it may load.
  $effect(() => {
    if (!settings.mapAllowed || !container || map) return;
    void start(container);
  });

  // Another photo: the same map moves there.
  $effect(() => {
    const [x, y] = [lon, lat];
    if (!map) return;
    map.jumpTo({ center: [x, y], zoom: PLACE_ZOOM });
    if (ready) (map.getSource("place") as GeoJSONSource | undefined)?.setData(point(x, y));
  });

  // Turned off in the settings: the map goes.
  $effect(() => {
    if (settings.mapAllowed || !map) return;
    map.remove();
    map = null;
    ready = false;
  });

  onDestroy(() => {
    map?.remove();
    map = null;
  });
</script>

{#if !settings.mapAllowed}
  <div class="consent">
    <p class="text-secondary">{t("info.mapConsent")}</p>
    <button class="button" type="button" onclick={() => setSetting("mapAllowed", true)}>{t("map.allow")}</button>
  </div>
{:else if !failed}
  <div class="mini">
    <div class="canvas" bind:this={container}></div>
    <button class="open" type="button" title={t("info.mapOpen")} aria-label={t("info.mapOpen")} onclick={() => onopen?.()}></button>
  </div>
  <p class="credit text-secondary">{t("info.mapCredit")}</p>
{/if}

<style>
  .mini {
    position: relative;
    height: 160px;
    border-radius: var(--radius);
    overflow: hidden;
    box-shadow: 0 0 0 var(--border-width) var(--separator);
  }

  .canvas {
    position: absolute;
    inset: 0;
  }

  .open {
    position: absolute;
    inset: 0;
    border: 0;
    background: none;
    cursor: pointer;
  }

  .open:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: calc(-1 * var(--focus-width));
  }

  .credit {
    margin: var(--space-1) 0 0;
    font-size: var(--font-size-sm);
  }

  .consent {
    display: grid;
    gap: var(--space-2);
    justify-items: start;
    padding: var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-raised);
    box-shadow: 0 0 0 var(--border-width) var(--separator);
  }

  .consent p {
    margin: 0;
    font-size: var(--font-size-sm);
  }
</style>
