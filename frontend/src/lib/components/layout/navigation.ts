/** The sidebar entries and the `data-view` name of each route, for the root layout. */

import type { NavItem } from './AppSidebar.svelte';

/** Every page stays in the navigation; pages not in this build show `NotInThisBuild`. */
export const NAV_ITEMS: NavItem[] = [
  { href: '/search', label: 'Search', icon: 'search', route: 'search' },
  { href: '/', label: 'Dashboard', icon: 'dashboard', route: 'dashboard' },
  { href: '/discover', label: 'Discover', icon: 'movie_filter', route: 'discover' },
  { href: '/library', label: 'Library', icon: 'video_library', route: 'library' },
  { href: '/calendar', label: 'Calendar', icon: 'calendar_month', route: 'calendar' },
  { href: '/downloads', label: 'Downloads', icon: 'cloud_download', route: 'downloads' },
  { href: '/torrents', label: 'Torrents', icon: 'downloading', route: 'torrents' },
  { href: '/settings', label: 'Settings', icon: 'settings_suggest', route: 'settings' },
];

/** The `data-view` attribute value for a path, used by page-specific CSS. */
export function viewNameFor(path: string): string {
  if (path === '/') return 'dashboard';
  if (path.startsWith('/tv/')) return 'media/tv';
  if (path.startsWith('/movie/')) return 'media/movie';
  if (path.startsWith('/collection/')) return `collection/${path.split('/')[2] ?? ''}`;
  return path.split('/')[1] || 'dashboard';
}
