/**
 * Where the map comes from (#29): OpenFreeMap, free and without a key
 * (docs/plaene/grundlagen.md). If the service changes, only this line and
 * the CSP in tauri.conf.json change.
 */
export const STYLE_URL = "https://tiles.openfreemap.org/styles/liberty";

/** Zoom of the small map in the details (#48) and of the big one at a place. */
export const PLACE_ZOOM = 13;

/**
 * A colour token as the map wants it: `rgb(…)`. The map knows no CSS
 * variables, and a token made with color-mix() (the macOS accent colour)
 * computes to `color(srgb …)`, which it cannot read either: so the colour
 * is painted on one pixel and read back.
 */
export function tokenColour(name: string): string {
  const probe = document.createElement("span");
  probe.style.color = `var(${name})`;
  document.body.append(probe);
  const colour = getComputedStyle(probe).color;
  probe.remove();
  const context = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  if (!context) return colour;
  context.fillStyle = colour;
  context.fillRect(0, 0, 1, 1);
  const [r, g, b] = context.getImageData(0, 0, 1, 1).data;
  return `rgb(${r}, ${g}, ${b})`;
}
