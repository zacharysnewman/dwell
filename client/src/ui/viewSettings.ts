// The view's settings (the settings menu, kept per browser): the exposure, the clouds, the field of
// view and the arms, with their ranges and validation of stored values. The renderer that uses them
// is the Rust client's. The height fog is not a setting: it is fixed look data (shared/look/fog.json).

/** Tone mapping exposure: 1 leaves the lights as set. */
export const DEFAULT_EXPOSURE = 1;
export const EXPOSURE_LIMITS = { min: 0.4, max: 2.5 } as const;

/** Clamps an exposure into range; anything missing or not a number takes the default. */
export function sanitizeExposure(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value)
    ? Math.min(EXPOSURE_LIMITS.max, Math.max(EXPOSURE_LIMITS.min, value))
    : DEFAULT_EXPOSURE;
}

/**
 * The sky's clouds (dwell-look's clouds.rs): Low, the flat 2D deck, or off. The volumetric clouds
 * (clouds.json `tiers` medium and high, CLOUDS.md §8) are rolled back (owner, 2026-12-13: "Our 3D
 * clouds look pretty bad right now … let's roll those back and just have 2D clouds in all
 * performance settings").
 */
export const CLOUD_QUALITIES = ['off', 'low'] as const;
export type CloudQuality = (typeof CLOUD_QUALITIES)[number];

/** The 2D deck everywhere (desktops and phones). */
export function defaultClouds(_mobile: boolean): CloudQuality {
  return 'low';
}

/** A stored Clouds setting; a volumetric one (`medium`, `high`, before 0.79.1) or anything else
 * (missing, unknown) takes the device's default. */
export function sanitizeClouds(value: unknown, mobile: boolean): CloudQuality {
  return CLOUD_QUALITIES.find((q) => q === value) ?? defaultClouds(mobile);
}

/**
 * The light shafts, the volumetric glow rays (dwell-look's shafts.rs, ADR 0064): Low draws them at
 * a quarter of the resolution with fewer samples, High at half. Owner, 2026-11-07: "Full quality
 * everywhere with a cheaper version as a 'low' setting", so High on phones too.
 */
export const SHAFT_QUALITIES = ['off', 'low', 'high'] as const;
export type ShaftQuality = (typeof SHAFT_QUALITIES)[number];
export const DEFAULT_SHAFTS: ShaftQuality = 'high';

/** A stored Light shafts setting; anything else (missing, unknown) takes the fallback (High). */
export function sanitizeShafts(
  value: unknown,
  fallback: ShaftQuality = DEFAULT_SHAFTS,
): ShaftQuality {
  return SHAFT_QUALITIES.find((q) => q === value) ?? fallback;
}

/**
 * Bloom, the glow round self-lit surfaces (dwell-look's bloom.rs, WORK_QUEUE item 19): Low draws its
 * chain at half of High's resolution; Off draws none. A phone and a CPU adapter never draw it,
 * whatever this says (render/bloom.rs `bloom_for`).
 */
export const BLOOM_QUALITIES = ['off', 'low', 'high'] as const;
export type BloomQuality = (typeof BLOOM_QUALITIES)[number];
export const DEFAULT_BLOOM: BloomQuality = 'high';

/** A stored Bloom setting; anything else (missing, unknown) takes the fallback (High). */
export function sanitizeBloom(
  value: unknown,
  fallback: BloomQuality = DEFAULT_BLOOM,
): BloomQuality {
  return BLOOM_QUALITIES.find((q) => q === value) ?? fallback;
}

/** The Field of view setting: vertical degrees (dwell-lod's `base_fov` narrows it on wide screens). */
export const DEFAULT_FOV = 75;
export const FOV_LIMITS = { min: 60, max: 100 } as const;
/** The record the view's settings are stored in (append-only: other fields kept on rewrite). */
export const VIEW_KEY = 'dwell.view';

/** A stored view record's FOV: clamped and rounded to whole degrees, else the default. */
export function sanitizeFovSetting(record: unknown): number {
  const v =
    typeof record === 'object' && record !== null
      ? (record as Record<string, unknown>).fovDeg
      : undefined;
  return typeof v === 'number' && Number.isFinite(v)
    ? Math.round(Math.min(FOV_LIMITS.max, Math.max(FOV_LIMITS.min, v)))
    : DEFAULT_FOV;
}

/** A stored view record's Show your arms setting (docs/CHARACTERS.md §5): on unless stored off. */
export function sanitizeShowArms(record: unknown): boolean {
  const v =
    typeof record === 'object' && record !== null
      ? (record as Record<string, unknown>).showArms
      : undefined;
  return v !== false;
}

/**
 * A stored view record's Leaf cards setting (shared/look/leaves.json `cards`; BUGS.md #72): on
 * unless stored off (a record from before it has none).
 */
export function sanitizeLeafCards(record: unknown): boolean {
  const v =
    typeof record === 'object' && record !== null
      ? (record as Record<string, unknown>).leafCards
      : undefined;
  return v !== false;
}

/** The view record to store: the stored one's other fields kept (newer builds' fields survive). */
export function viewRecord(
  stored: unknown,
  fovDeg: number,
  showArms = true,
  leafCards = true,
): Record<string, unknown> {
  const base =
    typeof stored === 'object' && stored !== null && !Array.isArray(stored)
      ? (stored as Record<string, unknown>)
      : {};
  return { ...base, fovDeg, showArms, leafCards };
}
