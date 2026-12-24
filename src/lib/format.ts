// Locale-aware formatting for everything the UI shows. Never format numbers,
// dates or sizes by hand (Dessau writing rule): separators and order differ.

import type { Locale } from "./i18n/index.svelte";

/** Narrow no-break space between a number and its unit. Deliberate, keep it. */
export const NNBSP = " ";

const intlTag: Record<Locale, string> = { de: "de-DE", en: "en-GB" };

export function formatNumber(value: number, locale: Locale, maxFractionDigits = 1): string {
  return new Intl.NumberFormat(intlTag[locale], { maximumFractionDigits: maxFractionDigits }).format(value);
}

/** Takes a ratio (0.42), not a percentage. */
export function formatPercent(ratio: number, locale: Locale): string {
  const n = new Intl.NumberFormat(intlTag[locale], { maximumFractionDigits: 0 }).format(ratio * 100);
  return `${n}${NNBSP}%`;
}

const SIZE_UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

/** Decimal units (1 KB = 1000 B), as Finder shows them. */
export function formatFileSize(bytes: number, locale: Locale): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < SIZE_UNITS.length - 1) {
    value /= 1000;
    unit++;
  }
  return `${formatNumber(value, locale, unit === 0 ? 0 : 1)}${NNBSP}${SIZE_UNITS[unit]}`;
}

/**
 * When a photo was taken, as the camera's clock said (`2023-08-12T14:32:10`,
 * from EXIF). Shown as that wall-clock time, never moved to another zone:
 * a photo taken at noon in Tokyo stays at noon.
 */
export function formatDateTime(iso: string, locale: Locale): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(iso);
  if (!match) return iso;
  const [, y, mo, d, h, mi] = match.map(Number);
  // UTC in and UTC out: no time zone can shift the clock.
  const date = new Date(Date.UTC(y, mo - 1, d, h, mi));
  return new Intl.DateTimeFormat(intlTag[locale], {
    dateStyle: "long",
    timeStyle: "short",
    timeZone: "UTC",
  }).format(date);
}

/** The aperture as photographers write it: f/2.8, f/2,8 in German. */
export function formatAperture(fNumber: number, locale: Locale): string {
  return `f/${formatNumber(fNumber, locale, 1)}`;
}

/** Exposure time as cameras show it: 1/250 s for fractions of a second, else 0.6 s or 2 s. */
export function formatExposure(seconds: number, locale: Locale): string {
  if (seconds < 1) {
    const inverse = 1 / seconds;
    const denominator = Math.round(inverse);
    if (denominator > 1 && Math.abs(inverse - denominator) / denominator < 0.05)
      return `1/${denominator}${NNBSP}s`; // 1/8000, never 1/8.000
  }
  return `${formatNumber(seconds, locale, 1)}${NNBSP}s`;
}

export function formatFocalLength(mm: number, locale: Locale): string {
  return `${formatNumber(mm, locale, 1)}${NNBSP}mm`;
}

/** 12 MP for 4032 × 3024. */
export function formatMegapixels(width: number, height: number, locale: Locale): string {
  const mp = (width * height) / 1_000_000;
  return `${formatNumber(mp, locale, mp < 10 ? 1 : 0)}${NNBSP}MP`;
}

const COMPASS: Record<Locale, { n: string; s: string; e: string; w: string }> = {
  de: { n: "N", s: "S", e: "O", w: "W" },
  en: { n: "N", s: "S", e: "E", w: "W" },
};

/** 52.5200° N, 13.4050° E: four decimals are about ten metres. */
export function formatCoordinates(latitude: number, longitude: number, locale: Locale): string {
  const c = COMPASS[locale];
  const part = (value: number, positive: string, negative: string) =>
    `${new Intl.NumberFormat(intlTag[locale], { minimumFractionDigits: 4, maximumFractionDigits: 4 }).format(
      Math.abs(value),
    )}°${NNBSP}${value < 0 ? negative : positive}`;
  return `${part(latitude, c.n, c.s)}, ${part(longitude, c.e, c.w)}`;
}

/** "Lissabon, Distrikt Lissabon, Portugal" (#85): section, town, region and country in `locale`, each once. */
export function formatPlace(
  place: { district?: { en: string; de: string }; city?: { en: string; de: string }; region?: { en: string; de: string }; country: string },
  locale: string,
): string {
  const pick = (n?: { en: string; de: string }) => (n ? (locale.startsWith("de") ? n.de : n.en) : undefined);
  let country: string | undefined = place.country;
  try {
    country = new Intl.DisplayNames([locale], { type: "region" }).of(place.country) ?? place.country;
  } catch {
    // An unknown code stays as it is.
  }
  const parts: string[] = [];
  for (const part of [pick(place.district), pick(place.city), pick(place.region), country]) {
    if (part && !parts.includes(part)) parts.push(part);
  }
  return parts.join(", ");
}
