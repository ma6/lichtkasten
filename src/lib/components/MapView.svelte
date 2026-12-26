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

  /** A photo's place, for the small map in the details (#48). */
  export function startMapAtPhoto(lat: number, lon: number): void {
    lastView = { center: [lon, lat], zoom: PLACE_ZOOM + 2 };
  }
</script>

<script lang="ts">
  // The map (#29): photos of the photo folders (#47) that know where they were
  // taken, bundled into circles with a count. Nothing is loaded from the
  // internet before "Load Map" was chosen once (settings.mapAllowed); the
  // map library itself is part of the app. With it, the photos in the part
  // of the map shown: a strip below a large map or, in the layout "grid"
  // (#102), a grid beside a small one. Both also work when the map can't be
  // reached. The layouts differ in CSS only as far as the map goes: it stays
  // the same element, so switching neither loads nor moves it.
  //
  // The photos are those of the open collection (#103), so selecting them and
  // all that can be done with them is the same as in the timeline; the map
  // only says which of them are in view (setWithin).
  import { onDestroy, untrack, type Snippet } from "svelte";
  import type { GeoJSONSource, Map as MapLibre, MapGeoJSONFeature, Marker } from "maplibre-gl";
  import "maplibre-gl/dist/maplibre-gl.css";
  import { i18n, t } from "$lib/i18n/index.svelte";
  import { formatNumber } from "$lib/format";
  import { folder, found, setSelection, setWithin, visible, type Entry } from "$lib/folder/folder.svelte";
  import { only } from "$lib/grid/selection";
  import { MAP_LAYOUTS, setSetting, settings } from "$lib/settings.svelte";
  import { PLACE_ZOOM, STYLE_URL, tokenColour } from "$lib/map/style";
  import { boundsOf, commonPlace, nameOf, pointsIn, toGeoJSON, type MapPoint } from "$lib/map/points";
  import { hasPhotoFolders } from "$lib/photo-folders.svelte";
  import ViewHead from "./ViewHead.svelte";
  import NoPhotoFolders from "./NoPhotoFolders.svelte";

  interface Props {
    /** The grid of the main window: in one row or not, and what to do with the photo under the pointer. */
    photos: Snippet<[entries: Entry[], strip: boolean, onpoint: (name: string | null) => void]>;
    /** Search, order, size and more, as above every grid. */
    toolset: Snippet;
    /** Instead of the photos when the search finds none. */
    nohits: Snippet;
    /** The details beside the photos, if they are shown. */
    info?: Snippet;
    /** Instead of the count, with several photos selected. */
    chosen?: string;
    /** Other photos after moving the map: the grid starts over. */
    onmoved: () => void;
    /** The way back (#97), if there is one, and where to. */
    onback?: () => void;
    backTo?: string;
  }

  let { photos, toolset, nohits, info, chosen, onmoved, onback, backTo }: Props = $props();

  /** At most this many thumbnails in the strip, the newest. */
  const STRIP_MAX = 200;

  let offline = $state(false);
  let container = $state<HTMLDivElement>();
  let map: MapLibre | null = null;
  let marker: Marker | null = null;
  /** The map library is being loaded; the view may be gone when it is there. */
  let starting = false;
  let gone = false;

  /** The points of the photos there are: one in the Trash leaves the map, too. */
  const points = $derived.by(() => {
    if (!folder.points || folder.status !== "done") return folder.points;
    const names = new Set(folder.entries.map((e) => e.name));
    return folder.points.filter((p) => names.has(nameOf(p)));
  });
  /** While searching, the map shows only what was found. */
  const onMap = $derived.by(() => {
    if (!points || folder.query.trim() === "") return points;
    const names = new Set(found().map((e) => e.name));
    return points.filter((p) => names.has(nameOf(p)));
  });
  const byName = $derived(new Map(points?.map((p) => [nameOf(p), p])));

  /** The photo under the pointer, else the selected one, is marked on the map (#101). */
  let hovered = $state<string | null>(null);
  const marked = $derived(byName.get(hovered ?? "") ?? byName.get(folder.selected ?? "") ?? null);

  /** Whether other photos are in view now. */
  function updateInView(): boolean {
    if (!map || !points) return false;
    const b = map.getBounds();
    const inside = pointsIn(points, { west: b.getWest(), south: b.getSouth(), east: b.getEast(), north: b.getNorth() });
    if (!setWithin(new Set(inside.map(nameOf)))) return false;
    // A photo that goes from under the pointer does not say so.
    hovered = null;
    return true;
  }

  /** What the map has drawn; the ids of its features are indices in it. */
  let drawn: MapPoint[] = [];
  $effect(() => {
    const list = onMap;
    if (!list) return;
    untrack(() => {
      const source = map?.getSource("photos") as GeoJSONSource | undefined;
      if (!source || (list.length === drawn.length && list.every((p, i) => p === drawn[i]))) return;
      drawn = list;
      source.setData(toGeoJSON(list));
      updateInView();
    });
  });

  async function startMap(element: HTMLDivElement) {
    starting = true;
    const maplibre = (await import("maplibre-gl")).default;
    starting = false;
    if (gone || !settings.mapAllowed) return;
    const accent = tokenColour("--accent");
    const accentText = tokenColour("--accent-text");
    const box = lastView ? null : boundsOf(points ?? []);
    map = new maplibre.Map({
      container: element,
      style: STYLE_URL,
      bounds: box ?? undefined,
      fitBoundsOptions: { padding: 48, maxZoom: 14 },
      center: box ? undefined : (lastView?.center ?? [10, 50]),
      zoom: box ? undefined : (lastView?.zoom ?? 3),
      attributionControl: { compact: false },
      dragRotate: false,
      pitchWithRotate: false,
    });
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
      drawn = onMap ?? [];
      map.addSource("photos", { type: "geojson", data: toGeoJSON(drawn), cluster: true, clusterRadius: 48, clusterMaxZoom: 16 });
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
      mark(marked);
    });
    map.on("moveend", () => {
      if (updateInView()) onmoved();
      // Its name may have to turn the other way now.
      mark(marked);
      if (!map) return;
      const c = map.getCenter();
      lastView = { center: [c.lng, c.lat], zoom: map.getZoom() };
    });
    map.on("click", "clusters", (event) => void zoomInto(event.features?.[0]));
    map.on("click", "photo", (event) => {
      const id = event.features?.[0]?.properties?.id;
      const point = typeof id === "number" ? drawn[id] : undefined;
      if (point) setSelection(only(nameOf(point)));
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
    map.on("mouseenter", "clusters", (event) => void nameGroup(event.features?.[0]));
    map.on("mouseenter", "photo", (event) => {
      const id = event.features?.[0]?.properties?.id;
      const point = typeof id === "number" ? drawn[id] : undefined;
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
  $effect(() => mark(marked));

  /** The place most photos of a group were taken in, as the tooltip. */
  async function nameGroup(feature: MapGeoJSONFeature | undefined) {
    if (!map || !feature) return;
    const source = map.getSource("photos") as GeoJSONSource;
    const leaves = await source.getClusterLeaves(feature.properties.cluster_id, 500, 0);
    const members = leaves.map((f) => drawn[f.properties?.id as number]).filter((p): p is MapPoint => p !== undefined);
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
    if (!settings.mapAllowed || !container || !points || points.length === 0 || map || starting) return;
    void startMap(container);
  });

  // Turned off in the settings meanwhile: the map goes.
  $effect(() => {
    if (settings.mapAllowed || !map) return;
    map.remove();
    map = marker = null;
    setWithin(null);
  });

  onDestroy(() => {
    gone = true;
    map?.remove();
    map = marker = null;
  });

  const beside = $derived(settings.mapLayout === "grid");
  const filled = $derived(points !== null && points.length > 0);
  /** Until the entries are read, the points know how many there will be. */
  const inView = $derived(
    folder.status === "done" ? visible().map((e) => e.name) : (points ?? []).map(nameOf).filter((n) => folder.within?.has(n) ?? true),
  );
  const newestFirst = $derived(folder.sort.key === "taken" && folder.sort.desc);
  const summary = $derived.by(() => {
    if (!filled) return "";
    if (chosen) return chosen;
    // The count first: a narrow window cuts off the end.
    const n = (v: number) => formatNumber(v, i18n.locale);
    const searching = folder.query.trim() !== "";
    const parts = [
      searching
        ? t("search.shown", { n: n(inView.length), total: n(folder.within?.size ?? points?.length ?? 0) })
        : t("map.inView", { count: inView.length, n: n(inView.length) }),
    ];
    // Where most photos in view were taken (#85).
    const place = commonPlace(inView.flatMap((n) => byName.get(n) ?? []), i18n.locale);
    if (place) parts.push(place);
    if (!beside && newestFirst && inView.length > STRIP_MAX) parts.push(t("map.more", { n: formatNumber(STRIP_MAX, i18n.locale) }));
    return parts.join(" · ");
  });
  const inStrip = $derived(visible().slice(0, STRIP_MAX));
  const point = (name: string | null) => (hovered = name);
</script>

<section class="view" aria-label={t("map.title")}>
  <ViewHead title={t("map.title")} subtitle={summary} hint={summary} {onback} {backTo}>
    {#snippet tools()}
      {#if filled}
        {@render toolset()}
        <div class="segmented" role="radiogroup" aria-label={t("map.layout")}>
          {#each MAP_LAYOUTS as value (value)}
            <label title={t(`map.layouts.${value}`)}>
              <input
                type="radio"
                name="map-layout"
                aria-label={t(`map.layouts.${value}`)}
                {value}
                checked={settings.mapLayout === value}
                onchange={() => void setSetting("mapLayout", value)}
              /><span class="word">{t(`map.layouts.${value}`)}</span>
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path
                  d={value === "grid" ? "M2 2.5h5v5H2zM9 2.5h5v5H9zM2 9h5v5H2zM9 9h5v5H9z" : "M2 2.5h12v6H2zM2 11h3v3H2zM6.5 11h3v3h-3zM11 11h3v3h-3z"}
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.2"
                  stroke-linejoin="round"
                />
              </svg>
            </label>
          {/each}
        </div>
      {/if}
    {/snippet}
  </ViewHead>
  <div class="body">
  <div class="screen">
  <div class={["map-view", { beside: beside && filled }]}>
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

  {#if filled}
    {#if folder.status === "done" && visible().length === 0}
      <div class="none">
        {#if found().length === 0 && folder.query.trim() !== ""}
          {@render nohits()}
        {:else}
          <p class="text-secondary">{t("map.noneHere")}</p>
        {/if}
      </div>
    {:else if beside}
      {@render photos(visible(), false, point)}
    {:else}
      {@render photos(inStrip, true, point)}
    {/if}
  {/if}
  </div>
  </div>
  {#if filled}{@render info?.()}{/if}
  </div>
</section>

<style>
  .view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  /* Without the details, which take some of the room. */
  .screen {
    container: map-screen / inline-size;
    flex: 1;
    min-width: 0;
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

  .none {
    display: grid;
    justify-items: start;
    gap: var(--space-3);
    min-height: 88px;
    align-content: start;
  }

  .none p {
    margin: 0;
  }

  .segmented svg {
    display: none;
    width: 16px;
    height: 16px;
  }

  /* Little room beside the other tools: pictures instead of words. */
  @container view-head (max-width: 960px) {
    .word {
      display: none;
    }

    .segmented svg {
      display: block;
    }

    .segmented label {
      padding: 0 var(--space-2);
    }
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

  /* The layout "grid" (#102): the photos have most of the room, the map
     stays put beside them. */
  .beside {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
    grid-template-rows: minmax(0, 1fr);
    gap: var(--space-4);
  }

  /* The width for the photos is the same with and without a scroll bar. */
  .beside > :global(.grid) {
    overflow-y: scroll;
  }

  .beside > .map-box {
    min-height: 0;
  }

  .beside > .consent {
    align-content: start;
  }

  /* Too narrow for two columns: the map above, the photos below. */
  @container map-screen (max-width: 620px) {
    .beside {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(200px, 34%) minmax(0, 1fr);
    }

    .beside:has(.consent) {
      grid-template-rows: auto minmax(0, 1fr);
    }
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

  /* The grid keeps room for the ring around a photo; the photos line up
     with the map all the same. */
  .map-view > :global(.grid) {
    margin: calc(-1 * var(--space-1));
  }
</style>
