/**
 * Unified MediaCard contract.
 *
 * Merges the two legacy cards:
 * - components/MediaCard.svelte (library/dashboard; SonarrSeries | RadarrMovie)
 * - components/cards/MediaCard.svelte (discover/media; individual props)
 */

export type MediaCardViewMode = 'grid' | 'list' | 'banner';

export interface MediaCardItem {
  id: number | string;
  title: string;
  year?: number;
  posterUrl?: string | null;
  backdropUrl?: string | null;
  voteAverage?: number;
  overview?: string;
  mediaType?: 'movie' | 'tv';
  runtime?: number;
  // Identity (for detail links and live download matching)
  tmdbId?: number;
  tvdbId?: number;
  // Library fields (Sonarr/Radarr)
  monitored?: boolean;
  hasFile?: boolean;
  sizeOnDisk?: number;
  // Series stats
  episodeCount?: number;
  episodeFileCount?: number;
  seasonCount?: number;
  seriesStatus?: string;
  // Link
  href?: string;
}

export interface MediaCardBadge {
  text: string;
  variant?: string;
  color?: string;
}

export type LibraryStatusColor = 'blue' | 'yellow' | 'red' | 'green' | 'purple' | 'gray';

export interface MediaCardProps {
  item: MediaCardItem;
  viewMode?: MediaCardViewMode;
  showProgressBar?: boolean;
  showStatusBar?: boolean;
  showBadges?: boolean;
  showActions?: boolean;
  badge?: MediaCardBadge;
  statusType?: LibraryStatusColor | string | null;
  statusLabel?: string | null;
  hideDetailsButton?: boolean;
  onclick?: () => void;
}

/** Named colour tokens → CSS custom property values. */
export const STATUS_COLORS: Record<LibraryStatusColor, string> = {
  blue: 'var(--cui-info, #3b82f6)',
  yellow: 'var(--cui-warning, #f59e0b)',
  red: 'var(--cui-danger, #ef4444)',
  green: 'var(--cui-success, #22c55e)',
  purple: 'var(--cui-accent, #a855f7)',
  gray: 'var(--cui-text-tertiary, #6b7280)',
};

/** Resolve a statusType (named token or raw colour) to a CSS colour value. */
export function resolveStatusColor(type: string | null | undefined): string {
  if (!type) return 'transparent';
  return (STATUS_COLORS as Record<string, string>)[type] ?? type;
}
