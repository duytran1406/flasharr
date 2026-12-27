import type { BreadcrumbItem } from '@media-set/core-ui';
import type { PageHeaderState } from '$lib/stores/pageHeader.svelte';

const HOME: BreadcrumbItem = { label: 'Home', href: '/', isHome: true };

/**
 * Builds the Lucian #415 breadcrumb trail for the shell PageHeader from the
 * active route path and `pageHeader` store state.
 *
 * - Top-level routes & `/settings`: 2 steps (`Home › Title`)
 * - Arr subpages & Title Info (`/movie`, `/tv`, `/collection`): 3 real steps
 * - Library Management (`/library/series/[id]`, `/library/movie/[id]`): 4 real steps
 *   linking directly to `/library?tab=tv` or `/library?tab=movies`.
 */
export function buildHeaderBreadcrumbs(
  currentRoute: string,
  header: PageHeaderState,
): BreadcrumbItem[] {
  if (!header) {
    if (currentRoute.startsWith('/movie/')) {
      return [HOME, { label: 'Discover', href: '/discover' }, { label: 'Movie Details' }];
    }
    if (currentRoute.startsWith('/tv/')) {
      return [HOME, { label: 'Discover', href: '/discover' }, { label: 'Series Details' }];
    }
    if (currentRoute.startsWith('/collection/')) {
      return [HOME, { label: 'Discover', href: '/discover' }, { label: 'Collection' }];
    }
    if (currentRoute.startsWith('/library/series/')) {
      return [
        HOME,
        { label: 'Library', href: '/library' },
        { label: 'Series', href: '/library?tab=tv' },
        { label: 'Series Detail' },
      ];
    }
    if (currentRoute.startsWith('/library/movie/')) {
      return [
        HOME,
        { label: 'Library', href: '/library' },
        { label: 'Movies', href: '/library?tab=movies' },
        { label: 'Movie Detail' },
      ];
    }
    if (currentRoute === '/discover' || currentRoute.startsWith('/discover/')) {
      return [HOME, { label: 'Discover' }];
    }
    return [HOME];
  }

  if (header.kind === 'tabs') {
    return [HOME, { label: 'Settings' }];
  }

  if (currentRoute === '/') {
    return [HOME, { label: header.title || 'Dashboard' }];
  }

  if (currentRoute.startsWith('/library/series/')) {
    return [
      HOME,
      { label: 'Library', href: '/library' },
      { label: 'Series', href: '/library?tab=tv' },
      { label: header.title },
    ];
  }

  if (currentRoute.startsWith('/library/movie/')) {
    return [
      HOME,
      { label: 'Library', href: '/library' },
      { label: 'Movies', href: '/library?tab=movies' },
      { label: header.title },
    ];
  }

  if (currentRoute.startsWith('/movie/') || currentRoute.startsWith('/tv/')) {
    const parentHref = header.backHref?.startsWith('/library') ? '/library' : '/discover';
    const parentLabel = parentHref === '/library' ? 'Library' : 'Discover';
    return [HOME, { label: parentLabel, href: parentHref }, { label: header.title }];
  }

  if (currentRoute.startsWith('/collection/')) {
    return [HOME, { label: 'Discover', href: '/discover' }, { label: header.title }];
  }

  if (currentRoute.startsWith('/arr/')) {
    return [HOME, { label: 'Library', href: '/library' }, { label: header.title }];
  }

  return [HOME, { label: header.title }];
}
