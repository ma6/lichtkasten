<script lang="ts">
  // A face cut from a photo's thumbnail, round (#28). The area is from the
  // top left, 0 to 1; the thumbnail is placed once its size is known.
  import { convertFileSrc, isTauri } from "@tauri-apps/api/core";

  interface Props {
    path: string;
    x: number;
    y: number;
    w: number;
    h: number;
    /** Edge in CSS pixels. */
    size: number;
  }

  let { path, x, y, w, h, size }: Props = $props();

  let natural = $state<{ w: number; h: number } | null>(null);

  const src = $derived(isTauri() ? `${convertFileSrc(path, "lk-thumb")}?s=640` : "");

  /** The thumbnail scaled and moved so the face with some room fills the circle. */
  const place = $derived.by(() => {
    if (!natural) return null;
    const side = Math.max(w * natural.w, h * natural.h) * 1.5 || 1;
    const scale = size / side;
    const cx = (x + w / 2) * natural.w * scale;
    const cy = (y + h / 2) * natural.h * scale;
    return { width: natural.w * scale, left: size / 2 - cx, top: size / 2 - cy };
  });
</script>

<span class="face" style:width="{size}px" style:height="{size}px" aria-hidden="true">
  <img
    {src}
    alt=""
    draggable="false"
    style:visibility={place ? "visible" : "hidden"}
    style:width={place ? `${place.width}px` : undefined}
    style:left={place ? `${place.left}px` : undefined}
    style:top={place ? `${place.top}px` : undefined}
    onload={(e) => {
      const img = e.currentTarget as HTMLImageElement;
      natural = { w: img.naturalWidth, h: img.naturalHeight };
    }}
  />
</span>

<style>
  .face {
    position: relative;
    display: block;
    flex: none;
    overflow: hidden;
    border-radius: 50%;
    background: var(--surface-sunken);
  }

  img {
    position: absolute;
    max-width: none;
    height: auto;
  }
</style>
