<script lang="ts" module>
  import type { MapPosition } from "$lib/map/points";

  /** Where the map was last, to come back there (from its photos, #29). */
  let lastView: MapPosition | null = null;

  export function mapPosition(): MapPosition | null {
    return lastView;
  }

  /** Where the map starts next (#97); null: with all photos. */
  export function startMapAt(position: MapPosition | null): void {
    lastView = position;
  }
</script>

<script lang="ts">
  // The map (#29): photos of the photo folders (#47) that know where they were
  // taken, bundled into circles with a count. Nothing is loaded from the
  // internet before "Load Map" was chosen once (settings.mapAllowed); the
  // map library itself is part of the app. Below the map, a strip with the
  // photos in the part of the map shown; it also works when the map can't
  // be reached.
  import { onDestroy, onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
  import type { GeoJSONSource, Map as MapLibre, MapGeoJSONFeature, Marker } from "maplibre-gl";
  import "maplibre-gl/dist/maplibre-gl.css";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { setSetting, settings } from "$lib/settings.svelte";
  import { PLACE_ZOOM, STYLE_URL, tokenColour } from "$lib/map/style";
  import { boundsOf, commonPlace, newestFirst, pointsIn, toGeoJSON, type MapPoint } from "$lib/map/points";
  import { hasPhotoFolders, PHOTO_FOLDERS_EVENT } from "$lib/photo-folders.svelte";
  import ViewHead from "./ViewHead.svelte";
  import NoPhotoFolders from "./NoPhotoFolders.svelte";

  interface Props {
    /** "Show in Grid": these photos as a collection. */
    onshowgrid: (paths: string[]) => void;
    /** A click on a photo in the strip: these photos, that one large. */
    onopen: (paths: string[], path: string) => void;
    /** Start at this place (from the small map in the details, #48) instead of all photos. */
    focus?: { lat: number; lon: number } | null;
    /** The way back (#97), if there is one, and where to. */
    onback?: () => void;
    backTo?: string;
  }

  let { onshowgrid, onopen, focus = null, onback, backTo }: Props = $props();

  /** At most this many thumbnails in the strip, the newest. */
  const STRIP_MAX = 200;

  // Raw (#87): up to every photo of the photo folders, only ever replaced.
  let points = $state.raw<MapPoint[] | null>(null);
  let inView = $state.raw<MapPoint[]>([]);
  let offline = $state(false);
  let container = $state<HTMLDivElement>();
  let map: MapLibre | null = null;
  /** The photo under the pointer, or with the keyboard focus: marked on the map (#101). */
  let hovered = $state.raw<MapPoint | null>(null);
  let focused = $state.raw<MapPoint | null>(null);
  let marker: Marker | null = null;

  async function loadPoints() {
    const list = isTauri() ? await invoke<MapPoint[]>("map_points") : [];
    points = list;
    inView = [...list].sort(newestFirst);
  }
  void loadPoints();

  // A photo folder more or less.
  onMount(() => {
    if (!isTauri()) return;
    const stop = listen(PHOTO_FOLDERS_EVENT, () => void loadPoints());
    return () => void stop.then((f) => f());
  });

  function updateInView() {
    if (!map || !points) return;
    const b = map.getBounds();
    // A photo that goes from under the pointer does not say so.
    hovered = focused = null;
    inView = pointsIn(points, { west: b.getWest(), south: b.getSouth(), east: b.getEast(), north: b.getNorth() });
  }

  async function startMap(element: HTMLDivElement, list: MapPoint[]) {
    const maplibre = (await import("maplibre-gl")).default;
    const accent = tokenColour("--accent");
    const accentText = tokenColour("--accent-text");
    const box = focus || lastView ? null : boundsOf(list);
    map = new maplibre.Map({
      container: element,
      style: STYLE_URL,
      bounds: box ?? undefined,
      fitBoundsOptions: { padding: 48, maxZoom: 14 },
      center: box ? undefined : focus ? [focus.lon, focus.lat] : (lastView?.center ?? [10, 50]),
      zoom: box ? undefined : focus ? PLACE_ZOOM + 2 : (lastView?.zoom ?? 3),
      attributionControl: { compact: false },
      dragRotate: false,
      pitchWithRotate: false,
    });
    // Left without moving it, the map comes back here too.
    if (focus) lastView = { center: [focus.lon, focus.lat], zoom: PLACE_ZOOM + 2 };
    map.touchZoomRotate.disableRotation();
    marker = new maplibre.Marker({ element: markerElement() });
    map.addControl(new maplibre.NavigationControl({ showCompass: false }), "top-right");
    let styled = false;
    map.on("error", () => {
      // Without its style the map shows nothing; tiles that fail later
      // leave gaps, which the map shows itself.
      if (!styled) offline = true;
    });
    map.on("load", () => {
      styled = true;
      offline = false;
      if (!map) return;
      map.addSource("photos", { type: "geojson", data: toGeoJSON(list), cluster: true, clusterRadius: 48, clusterMaxZoom: 16 });
      map.addLayer({
        id: "clusters",
        type: "circle",
        source: "photos",
        filter: ["has", "point_count"],
        paint: {
          "circle-color": accent,
          "circle-stroke-color": accentText,
          "circle-stroke-width": 2,
          "circle-radius": ["step", ["get", "point_count"], 14, 10, 18, 100, 24, 1000, 30],
        },
      });
      map.addLayer({
        id: "cluster-count",
        type: "symbol",
        source: "photos",
        filter: ["has", "point_count"],
        layout: { "text-field": ["get", "point_count_abbreviated"], "text-font": ["Noto Sans Bold"], "text-size": 12 },
        paint: { "text-color": accentText },
      });
      map.addLayer({
        id: "photo",
        type: "circle",
        source: "photos",
        filter: ["!", ["has", "point_count"]],
        paint: { "circle-color": accent, "circle-radius": 7, "circle-stroke-color": accentText, "circle-stroke-width": 2 },
      });
      updateInView();
    });
    map.on("moveend", () => {
      updateInView();
      if (!map) return;
      const c = map.getCenter();
      lastView = { center: [c.lng, c.lat], zoom: map.getZoom() };
    });
    map.on("click", "clusters", (event) => void zoomInto(event.features?.[0]));
    map.on("click", "photo", (event) => {
      const id = event.features?.[0]?.properties?.id;
      const point = typeof id === "number" ? list[id] : undefined;
      if (point) onopen([point.path], point.path);
    });
    for (const layer of ["clusters", "photo"]) {
      map.on("mouseenter", layer, () => map && (map.getCanvas().style.cursor = "pointer"));
      map.on("mouseleave", layer, () => {
        if (!map) return;
        map.getCanvas().style.cursor = "";
        map.getCanvas().title = "";
      });
    }
    // The name of a group's place as its tooltip (#85).
    map.on("mouseenter", "clusters", (event) => void nameGroup(event.features?.[0], list));
    map.on("mouseenter", "photo", (event) => {
      const id = event.features?.[0]?.properties?.id;
      const point = typeof id === "number" ? list[id] : undefined;
      if (map && point) map.getCanvas().title = commonPlace([point], i18n.locale) ?? "";
    });
  }

  function markerElement(): HTMLElement {
    const element = document.createElement("div");
    element.className = "photo-marker";
    element.append(document.createElement("span"));
    return element;
  }

  /** Marks where a photo was taken, also inside a circle; the map stays where it is. */
  function mark(point: MapPoint | null) {
    if (!map || !marker) return;
    if (!point) {
      marker.remove();
      return;
    }
    const element = marker.getElement();
    const label = element.firstElementChild as HTMLElement;
    label.textContent = commonPlace([point], i18n.locale) ?? "";
    // The name turns inwards at the edges of the map.
    const { x, y } = map.project([point.lon, point.lat]);
    const { clientWidth, clientHeight } = map.getContainer();
    element.dataset.side = x < 100 ? "start" : x > clientWidth - 100 ? "end" : "middle";
    element.dataset.above = String(y > clientHeight - 60);
    marker.setLngLat([point.lon, point.lat]).addTo(map);
  }
  $effect(() => mark(hovered ?? focused));

  /** The place most photos of a group were taken in, as the tooltip. */
  async function nameGroup(feature: MapGeoJSONFeature | undefined, list: MapPoint[]) {
    if (!map || !feature) return;
    const source = map.getSource("photos") as GeoJSONSource;
    const leaves = await source.getClusterLeaves(feature.properties.cluster_id, 500, 0);
    const members = leaves.map((f) => list[f.properties?.id as number]).filter((p): p is MapPoint => p !== undefined);
    if (map) map.getCanvas().title = commonPlace(members, i18n.locale) ?? "";
  }

  /** A click on a circle: closer, until its photos stand apart. */
  async function zoomInto(feature: MapGeoJSONFeature | undefined) {
    if (!map || !feature || feature.geometry.type !== "Point") return;
    const source = map.getSource("photos") as GeoJSONSource;
    const zoom = await source.getClusterExpansionZoom(feature.properties.cluster_id);
    map.easeTo({ center: feature.geometry.coordinates as [number, number], zoom });
  }

  // The map starts once it may load and there is something to show.
  $effect(() => {
    if (!settings.mapAllowed || !container || !points || points.length === 0 || map) return;
    void startMap(container, points);
  });

  // Turned off in the settings meanwhile: the map goes.
  $effect(() => {
    if (settings.mapAllowed || !map) return;
    map.remove();
    map = marker = null;
  });

  onDestroy(() => {
    map?.remove();
    map = marker = null;
  });

  function thumb(point: MapPoint): string {
    return `${convertFileSrc(point.path, "lk-thumb")}?s=320&m=${point.modified}`;
  }

  const shown = $derived(inView.slice(0, STRIP_MAX));
  /** Where most photos in view were taken (#85). */
  const placeInView = $derived(commonPlace(inView, i18n.locale));
</script>

<section class="view" aria-label={t("map.title")}>
  <ViewHead title={t("map.title")} {onback} {backTo} />
  <div class="map-view">
  {#if points === null}
    <p class="message text-secondary">{t("map.loading")}</p>
  {:else if points.length === 0}
    <NoPhotoFolders message={hasPhotoFolders() ? t("map.noPlaces") : t("map.noFolders")} />
  {:else if !settings.mapAllowed}
    <div class="consent">
      <p>{t("map.consent")}</p>
      <p class="text-secondary">{t("map.later")}</p>
      <button class="button button--primary" type="button" onclick={() => setSetting("mapAllowed", true)}>
        {t("map.allow")}
      </button>
    </div>
  {:else}
    <div class="map-box">
      <div class="map" bind:this={container} role="region" aria-label={t("map.label")}></div>
      {#if offline}
        <p class="offline" role="status">{t("map.offline")}</p>
      {/if}
    </div>
  {/if}

  {#if points && points.length > 0}
    <div class="strip-head">
      <p class="text-secondary">
        {#if placeInView}<strong class="place">{placeInView}</strong> · {/if}{t("map.inView", { count: inView.length, n: formatNumber(inView.length, i18n.locale) })}{inView.length > STRIP_MAX
          ? ` · ${t("map.more", { n: formatNumber(STRIP_MAX, i18n.locale) })}`
          : ""}
      </p>
      <button class="button" type="button" disabled={inView.length === 0} onclick={() => onshowgrid(inView.map((p) => p.path))}>
        {t("map.showInGrid")}
      </button>
    </div>
    <ul class="strip" aria-label={t("map.strip")}>
      {#each shown as point (point.path)}
        <li>
          <button
            type="button"
            class="photo"
            title={point.path.slice(point.path.lastIndexOf("/") + 1)}
            onclick={() => onopen(inView.map((p) => p.path), point.path)}
            onpointerenter={() => (hovered = point)}
            onpointerleave={() => (hovered = null)}
            onfocus={(event) => (focused = event.currentTarget.matches(":focus-visible") ? point : null)}
            onblur={() => (focused = null)}
          >
            <img src={thumb(point)} alt="" loading="lazy" decoding="async" />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  </div>
</section>

<style>
  .view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .map-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4) var(--space-6);
  }

  .message,
  .consent {
    max-width: 36rem;
  }

  .consent {
    display: grid;
    justify-items: start;
    gap: var(--space-2);
  }

  .consent p {
    margin: 0;
  }

  .map-box {
    position: relative;
    flex: 1;
    min-height: 200px;
  }

  .map {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--surface-sunken);
  }

  /* Larger than the dots and the other way round, white in the accent
     colour, so it shows on a circle too. Made by the script, so global. */
  .map :global(.photo-marker) {
    z-index: 1;
    width: 22px;
    height: 22px;
    border: 5px solid var(--accent);
    border-radius: 50%;
    background: var(--accent-text);
    box-shadow:
      0 0 0 2px var(--accent-text),
      0 2px 8px 2px color-mix(in srgb, var(--slideshow) 45%, transparent);
    pointer-events: none;
  }

  .map :global(.photo-marker span) {
    position: absolute;
    top: calc(100% + var(--space-3));
    left: 50%;
    transform: translateX(-50%);
    max-width: 180px;
    padding: var(--space-1) var(--space-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    font-weight: var(--font-weight-medium);
    line-height: var(--line-height-tight);
    color: var(--text);
    background: var(--surface-raised);
    border-radius: var(--radius-sm);
    box-shadow: 0 1px 4px color-mix(in srgb, var(--slideshow) 35%, transparent);
  }

  .map :global(.photo-marker span:empty) {
    display: none;
  }

  .map :global(.photo-marker[data-side="start"] span) {
    left: 0;
    transform: none;
  }

  .map :global(.photo-marker[data-side="end"] span) {
    left: auto;
    right: 0;
    transform: none;
  }

  .map :global(.photo-marker[data-above="true"] span) {
    top: auto;
    bottom: calc(100% + var(--space-3));
  }

  .offline {
    position: absolute;
    inset: auto var(--space-4) var(--space-4) var(--space-4);
    margin: 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-raised);
    color: var(--text);
  }

  .strip-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .strip-head p {
    margin: 0;
  }

  .strip {
    display: flex;
    gap: var(--space-1);
    min-height: 88px;
    margin: 0;
    padding: 0 0 var(--space-1);
    overflow-x: auto;
    list-style: none;
  }

  .photo {
    display: block;
    width: 80px;
    height: 80px;
    padding: 0;
    overflow: hidden;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--surface-sunken);
    cursor: default;
  }

  .photo:focus-visible {
    outline: var(--focus-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .photo img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
