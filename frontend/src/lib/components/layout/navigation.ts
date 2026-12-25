/** The sidebar entries, Library Ops subnav entries, and `data-view` resolver for the root layout. */

import { createContext } from 'svelte';
import type { NavItem } from './AppSidebar.svelte';

/** Use the viewport's history only for in-app visits; direct links keep their href. */
export const [getBackHandler, setBackHandler] = createContext<(event: MouseEvent) => void>();

/** Primary application navigation rail entries. */
export const NAV_ITEMS = [
  { href: '/', label: 'Dashboard', icon: 'dashboard', route: 'dashboard' },
  { href: '/discover', label: 'Discover', icon: 'movie_filter', route: 'discover' },
  { href: '/calendar', label: 'Calendar', icon: 'calendar_month', route: 'calendar' },
  { href: '/library', label: 'Library', icon: 'video_library', route: 'library' },
  { href: '/arr/wanted', label: 'Library Ops', icon: 'tune', route: 'arr' },
  { href: '/downloads', label: 'Downloads', icon: 'cloud_download', route: 'downloads' },
  { href: '/dubbing', label: 'Dubbing', icon: 'dubbing', route: 'dubbing' },
  { href: '/settings', label: 'Settings', icon: 'settings_suggest', route: 'settings' },
] as const satisfies readonly NavItem[];

/** Embedded *arr operational sub-navigation strip shown on `/library*` and `/arr*` surfaces. */
export const LIBRARY_OPS_ITEMS = [
  { href: '/arr/wanted', label: 'Missing & Upgrades', icon: 'playlist_add_check' },
  { href: '/arr/queue', label: 'Active Queue', icon: 'queue' },
  { href: '/arr/history', label: 'Import History', icon: 'history' },
  { href: '/arr/blocklist', label: 'Blocklist', icon: 'block' },
  { href: '/arr/tasks', label: 'Schedules', icon: 'schedule' },
  { href: '/arr/settings', label: 'Profiles & Folders', icon: 'tune' },
] as const;

/** The `data-view` attribute value for a path, used by page-specific CSS. */
export function viewNameFor(path: string): string {
  if (path === '/') return 'dashboard';
  if (path.startsWith('/tv/')) return 'media/tv';
  if (path.startsWith('/movie/')) return 'media/movie';
  if (path.startsWith('/collection/')) return `collection/${path.split('/')[2] ?? ''}`;
  return path.split('/')[1] || 'dashboard';
}
