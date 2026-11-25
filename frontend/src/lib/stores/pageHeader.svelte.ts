import { writable } from 'svelte/store';
import type { SettingsTabId } from '$lib/components/settings/settingsTabs';

export interface PageHeaderTitle {
  kind: 'title';
  icon: string;
  title: string;
  accent?: string;
  backHref?: string;
}

export interface PageHeaderTabs {
  kind: 'tabs';
  tabs: readonly { id: SettingsTabId; label: string; icon: string }[];
  active: SettingsTabId;
  onSelect: (id: SettingsTabId) => void;
}

export type PageHeaderState = PageHeaderTitle | PageHeaderTabs | null;

/** What the current route wants shown in the shell header. */
export const pageHeader = writable<PageHeaderState>(null);
