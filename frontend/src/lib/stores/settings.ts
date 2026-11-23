/**
 * Legacy settings + Fshare account store (M9-10d).
 *
 * Rewired from legacy endpoints to the v2 API:
 * - GET /api/settings/general + GET /api/settings/downloads for settings
 * - /api/plugin-instances for Fshare accounts (plugin: fshare)
 */

import { writable, derived } from 'svelte/store';
import { get, post, put, del } from '$lib/api/client';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { CreatePluginInstance } from '$lib/api/generated/CreatePluginInstance';
import type { UpdatePluginInstance } from '$lib/api/generated/UpdatePluginInstance';
import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';

export interface Settings {
  download_path: string;
  max_concurrent_downloads: number;
  segments_per_download: number;
  rate_limit_enabled: boolean;
  rate_limit_mbps: number;
  auto_extract: boolean;
  debug_logs: boolean;
}

export interface FshareAccount {
  email: string;
  password?: string;
  rank: string;
  valid_until: number;
  quota_used: number;
  quota_total: number;
  is_active: boolean;
}

export interface AccountMutationResult {
  success: boolean;
  message?: string;
  persisted?: boolean;
}

interface SettingsStoreState {
  settings: Settings;
  accounts: FshareAccount[];
  loading: boolean;
  error: string | null;
  saveStatus: 'idle' | 'saving' | 'saved' | 'error';
}

function accountFromInstance(
  inst: PluginInstanceDto,
  statuses: ProviderStatusDto[],
): FshareAccount {
  // Match by plugin + name (the instance id is the plugin instance id).
  const status = statuses.find(
    (s) => s.plugin === 'fshare' && s.name === inst.name && s.enabled,
  );
  const message = status?.last_check?.message ?? '';

  // Parse the health message from backend/crates/providers/src/fshare/health.rs:
  // "VIP account, VIP until 2026-12-31" → rank=VIP, valid_until=<ts>
  // "Member account (VIP)" → rank=VIP, no date
  // "Free account, not VIP..." → rank=Free
  // "Logged in through the Fshare website..." → rank=Web (no details)
  const isVip = /\bVIP\b/i.test(message) || /\bPremium\b/i.test(message);
  const isFree = /\bFree\b/i.test(message);
  const isWeb = /\bwebsite\b/i.test(message);

  let rank = '';
  let valid_until = 0;

  if (isVip) {
    rank = 'VIP';
    // "VIP until 2026-12-31" → parse the date.
    const dateMatch = message.match(/until\s+(\d{4}-\d{2}-\d{2})/i);
    if (dateMatch) {
      const ts = Date.parse(dateMatch[1]);
      if (!isNaN(ts)) valid_until = Math.floor(ts / 1000);
    }
  } else if (isFree) {
    rank = 'Free';
  } else if (isWeb) {
    rank = 'Web';
  } else if (status?.last_check?.healthy) {
    // Health check passed but message didn't match known patterns.
    rank = 'Verified';
  } else if (status?.last_check) {
    // Health check failed; leave rank empty so the UI shows UNVERIFIED.
    rank = '';
  }

  return {
    email: String(inst.settings.email ?? ''),
    rank,
    valid_until,
    quota_used: 0,
    quota_total: 0,
    is_active: inst.enabled,
  };
}

function createSettingsStore() {
  const initialState: SettingsStoreState = {
    settings: {
      download_path: '/downloads', max_concurrent_downloads: 3, segments_per_download: 4,
      rate_limit_enabled: false, rate_limit_mbps: 0, auto_extract: false, debug_logs: true,
    },
    accounts: [], loading: false, error: null, saveStatus: 'idle',
  };

  const { subscribe, update } = writable<SettingsStoreState>(initialState);

  async function fetchSettings(): Promise<void> {
    update((state) => ({ ...state, loading: true, error: null }));
    try {
      const [downloads] = await Promise.all([
        get<{ download_root: string; max_concurrent: number }>('/api/settings/downloads'),
      ]);
      update((state) => ({
        ...state,
        settings: {
          ...state.settings,
          download_path: downloads.download_root || state.settings.download_path,
          max_concurrent_downloads: downloads.max_concurrent || state.settings.max_concurrent_downloads,
        },
        loading: false,
      }));
    } catch (err) {
      update((state) => ({
        ...state, loading: false,
        error: err instanceof Error ? err.message : 'Failed to fetch settings',
      }));
    }
  }

  async function saveSettings(newSettings: Partial<Settings>): Promise<boolean> {
    update((state) => ({ ...state, saveStatus: 'saving' }));
    try {
      await put('/api/settings/downloads', {
        download_root: newSettings.download_path ?? '/downloads',
        max_concurrent: newSettings.max_concurrent_downloads ?? 3,
        speed_limit_kib: null,
      });
      update((state) => ({
        ...state, settings: { ...state.settings, ...newSettings }, saveStatus: 'saved',
      }));
      setTimeout(() => update((state) => ({ ...state, saveStatus: 'idle' })), 2000);
      return true;
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to save settings';
      update((state) => ({ ...state, saveStatus: 'error', error: errorMsg }));
      setTimeout(() => update((state) => ({ ...state, saveStatus: 'idle' })), 2000);
      return false;
    }
  }

  async function fetchAccounts(): Promise<void> {
    try {
      const [instances, statuses] = await Promise.all([
        get<PluginInstanceDto[]>('/api/plugin-instances'),
        get<ProviderStatusDto[]>('/api/providers/status'),
      ]);
      update((state) => ({
        ...state,
        accounts: instances
          .filter((i) => i.plugin === 'fshare')
          .map((i) => accountFromInstance(i, statuses)),
      }));
    } catch {
      // keep current accounts
    }
  }

  async function addAccount(email: string, password: string): Promise<AccountMutationResult> {
    try {
      const existing = await get<PluginInstanceDto[]>('/api/plugin-instances');
      const inst = existing.find((i) => i.plugin === 'fshare' && i.settings.email === email);
      if (inst) {
        const body: UpdatePluginInstance = {
          name: inst.name, enabled: inst.enabled,
          settings: { ...inst.settings, email }, secrets: { password },
        };
        await put(`/api/plugin-instances/${encodeURIComponent(inst.id)}`, body);
      } else {
        const body: CreatePluginInstance = {
          plugin: 'fshare', name: email, enabled: true,
          settings: { email }, secrets: { password },
        };
        await post('/api/plugin-instances', body);
      }
      await fetchAccounts();
      return { success: true, message: 'Fshare account added.' };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to add account';
      update((state) => ({ ...state, error: errorMsg }));
      return { success: false, message: errorMsg };
    }
  }

  async function removeAccount(email: string): Promise<AccountMutationResult> {
    try {
      const existing = await get<PluginInstanceDto[]>('/api/plugin-instances');
      const inst = existing.find((i) => i.plugin === 'fshare' && i.settings.email === email);
      if (inst) await del(`/api/plugin-instances/${encodeURIComponent(inst.id)}`);
      await fetchAccounts();
      return { success: true, message: 'Account removed.' };
    } catch (err) {
      return { success: false, message: err instanceof Error ? err.message : 'Failed to remove account' };
    }
  }

  async function refreshAccount(email: string): Promise<AccountMutationResult> {
    try {
      const existing = await get<PluginInstanceDto[]>('/api/plugin-instances');
      const inst = existing.find((i) => i.plugin === 'fshare' && i.settings.email === email);
      if (inst) await post(`/api/plugin-instances/${encodeURIComponent(inst.id)}/test`);
      await fetchAccounts();
      return { success: true, message: 'Account refreshed.' };
    } catch (err) {
      return { success: false, message: err instanceof Error ? err.message : 'Network error' };
    }
  }

  async function hasAccounts(): Promise<boolean> {
    try {
      const [instances, statuses] = await Promise.all([
        get<PluginInstanceDto[]>('/api/plugin-instances'),
        get<ProviderStatusDto[]>('/api/providers/status'),
      ]);
      const accounts = instances.filter((i) => i.plugin === 'fshare');
      update((state) => ({
        ...state,
        accounts: accounts.map((i) => accountFromInstance(i, statuses)),
      }));
      return accounts.length > 0;
    } catch {
      return false;
    }
  }

  return {
    subscribe, fetchSettings, saveSettings, fetchAccounts, hasAccounts,
    addAccount, removeAccount, refreshAccount,
  };
}

export const settingsStore = createSettingsStore();

export const settings = derived(settingsStore, ($store) => $store.settings);
export const accounts = derived(settingsStore, ($store) => $store.accounts);
export const isLoadingSettings = derived(settingsStore, ($store) => $store.loading);
export const saveStatus = derived(settingsStore, ($store) => $store.saveStatus);

export function formatExpiry(timestamp: number): string {
  const date = new Date(timestamp * 1000);
  return date.toLocaleDateString('en-US', { year: 'numeric', month: 'short', day: 'numeric' });
}

export function formatQuota(used: number, total: number): string {
  return `${(used / 1024 ** 3).toFixed(2)} GB / ${(total / 1024 ** 3).toFixed(2)} GB`;
}

export function getQuotaPercentage(used: number, total: number): number {
  if (total === 0) return 0;
  return Math.round((used / total) * 100);
}
