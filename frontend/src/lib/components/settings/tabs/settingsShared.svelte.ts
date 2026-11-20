import { SvelteDate } from 'svelte/reactivity';
import type { TorBoxProfile } from '$lib/stores/system';

export type AccountProvider = 'fshare' | 'torbox';

export interface AccountRow {
  id: string;
  provider: AccountProvider;
  email: string;
  plan: string;
  expiry: string;
  active: boolean;
  subtitle?: string;
  profile?: TorBoxProfile | null;
}

export const METADATA_PROVIDERS = [
  {
    id: 'tmdb',
    name: 'TMDB',
    logo: '/images/integrations/tmdb.svg',
    url: 'https://www.themoviedb.org',
  },
  {
    id: 'tvdb',
    name: 'TheTVDB',
    logo: '/images/integrations/tvdb.png',
    url: 'https://thetvdb.com',
  },
] as const;

export function formatProfileDate(value: string | null | undefined): string {
  if (!value) return 'Profile unavailable';
  const date = new SvelteDate(value);
  return Number.isNaN(date.getTime())
    ? 'Profile unavailable'
    : date.toLocaleDateString('en-US', { year: 'numeric', month: 'short', day: 'numeric' });
}
