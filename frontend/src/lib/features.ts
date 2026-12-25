/**
 * Which build feature each page needs (ARCHITECTURE section 11).
 *
 * Feature names are the ones returned by `GET /api/capabilities`, so pages
 * avoid calling endpoints the server does not expose.
 */

export interface PageFeature {
  /** Name in `GET /api/capabilities`. */
  feature: string;
  /** What the page is, for the "not in this build" message. */
  label: string;
}

export const DUBBING_FEATURE = 'dubbing';

const ROUTES: ReadonlyArray<readonly [prefix: string, feature: PageFeature]> = [
  ['/settings', { feature: 'settings', label: 'Settings' }],
  ['/downloads', { feature: 'acquisitions', label: 'Downloads' }],
  ['/discover', { feature: 'discovery', label: 'Discover' }],
  ['/movie', { feature: 'discovery', label: 'Movie details' }],
  ['/tv', { feature: 'discovery', label: 'Series details' }],
  ['/collection', { feature: 'discovery', label: 'Collections' }],
  ['/library', { feature: 'library', label: 'Library' }],
  ['/calendar', { feature: 'library', label: 'Calendar' }],
  ['/dubbing', { feature: DUBBING_FEATURE, label: 'Dubbing' }],
];

const HOME: PageFeature = { feature: 'discovery', label: 'Home' };

/** The feature a path needs, or `null` when it needs none (for example `/setup`). */
export function featureForPath(path: string): PageFeature | null {
  if (path === '/' || path === '') return HOME;
  for (const [prefix, feature] of ROUTES) {
    if (path === prefix || path.startsWith(`${prefix}/`)) return feature;
  }
  return null;
}
