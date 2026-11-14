/**
 * Which build feature each page needs (ARCHITECTURE section 11).
 *
 * A page whose feature is missing from `GET /api/capabilities` renders
 * `NotInThisBuild` instead of its content, so it never calls an endpoint the
 * server does not have. Feature names are the ones the server lists.
 */

export interface PageFeature {
  /** Name in `GET /api/capabilities`. */
  feature: string;
  /** What the page is, for the "not in this build" message. */
  label: string;
}

const ROUTES: ReadonlyArray<readonly [prefix: string, feature: PageFeature]> = [
  ['/search', { feature: 'search', label: 'Search' }],
  ['/settings', { feature: 'settings', label: 'Settings' }],
  ['/downloads', { feature: 'acquisitions', label: 'Downloads' }],
  ['/torrents', { feature: 'torrents', label: 'Torrents' }],
  ['/discover', { feature: 'discovery', label: 'Discover' }],
  ['/movie', { feature: 'discovery', label: 'Movie details' }],
  ['/tv', { feature: 'discovery', label: 'Series details' }],
  ['/collection', { feature: 'discovery', label: 'Collections' }],
  ['/library', { feature: 'library', label: 'Library' }],
  ['/calendar', { feature: 'library', label: 'Calendar' }],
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
