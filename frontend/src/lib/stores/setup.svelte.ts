/**
 * Setup Wizard Store (KR1.3, Svelte 5 Runes).
 *
 * Persists first-run and reconfiguration onboarding through the v2 API client:
 * - Onboarding status combines `/api/setup/status` with `settingsStore.hasAccounts()`
 *   so post-AuthGate visits to `/setup` never bounce in a redirect loop with `/`.
 * - Explicit "Skip for now" stores `flasharr_setup_dismissed = '1'` in
 *   `sessionStorage` and `localStorage` so `+layout.svelte` lets the user enter `/`.
 * - `completeSetup()` upserts configured plugin instances (`fshare`, optional
 *   `torbox`, `tmdb`, `tvdb`), saves `/api/settings/downloads` and
 *   `/api/settings/library`, and reloads `settingsStore`.
 */

import { get, post, put } from '$lib/api/client';
import type { CreatePluginInstance } from '$lib/api/generated/CreatePluginInstance';
import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { SetupStatusResponse } from '$lib/api/generated/SetupStatusResponse';
import type { TestPluginSettings } from '$lib/api/generated/TestPluginSettings';
import type { UpdatePluginInstance } from '$lib/api/generated/UpdatePluginInstance';
import { settingsStore } from './settings';
import { toasts } from './toasts';

export const SETUP_DISMISSED_KEY = 'flasharr_setup_dismissed';

export type LibraryLinkKind = 'move' | 'hardlink' | 'symlink' | 'copy';

export interface DownloadSettingsPayload {
  download_root: string;
  max_concurrent: number;
  speed_limit_kib: number | null;
  segments_per_file: number;
  max_reassign_kib: number;
  auto_speed_up: boolean;
}

export interface LibrarySettingsPayload {
  movies_root: string;
  series_root: string;
  link_kind: LibraryLinkKind;
  symlink_real_base: string | null;
  auto_grab_enabled: boolean;
}

export interface WizardData {
  fshareEmail: string;
  fsharePassword: string;
  downloadPath: string;
  maxConcurrent: number;
  segmentsPerFile: number;
  maxReassignKib: number;
  autoSpeedUp: boolean;
  speedLimitKib: number | null;
  moviesRoot: string;
  seriesRoot: string;
  linkKind: LibraryLinkKind;
  symlinkRealBase: string | null;
  autoGrabEnabled: boolean;
  torboxEnabled: boolean;
  torboxApiKey: string;
  tmdbEnabled: boolean;
  tmdbApiKey: string;
  tvdbEnabled: boolean;
  tvdbApiKey: string;
  // Kept for compatibility with legacy components under components/setup/
  sonarrEnabled: boolean;
  sonarrUrl: string;
  sonarrApiKey: string;
  radarrEnabled: boolean;
  radarrUrl: string;
  radarrApiKey: string;
  jellyfinEnabled: boolean;
  jellyfinUrl: string;
  jellyfinApiKey: string;
}

export interface CheckSetupOptions {
  reconfigure?: boolean;
}

interface UpsertSpec {
  plugin: string;
  name: string;
  match?: (instance: PluginInstanceDto) => boolean;
  settings: Record<string, unknown>;
  secrets: Record<string, string | null>;
}

const VALID_LINK_KINDS: ReadonlySet<string> = new Set(['move', 'hardlink', 'symlink', 'copy']);

function defaultWizardData(): WizardData {
  return {
    fshareEmail: '',
    fsharePassword: '',
    downloadPath: '/downloads',
    maxConcurrent: 3,
    segmentsPerFile: 4,
    maxReassignKib: 512,
    autoSpeedUp: false,
    speedLimitKib: null,
    moviesRoot: '',
    seriesRoot: '',
    linkKind: 'move',
    symlinkRealBase: null,
    autoGrabEnabled: false,
    torboxEnabled: false,
    torboxApiKey: '',
    tmdbEnabled: false,
    tmdbApiKey: '',
    tvdbEnabled: false,
    tvdbApiKey: '',
    sonarrEnabled: false,
    sonarrUrl: 'http://localhost:8989',
    sonarrApiKey: '',
    radarrEnabled: false,
    radarrUrl: 'http://localhost:7878',
    radarrApiKey: '',
    jellyfinEnabled: false,
    jellyfinUrl: 'http://localhost:8096',
    jellyfinApiKey: '',
  };
}

function getStorages(): Storage[] {
  const list: Storage[] = [];
  if (typeof globalThis !== 'undefined') {
    try {
      if (globalThis.sessionStorage) list.push(globalThis.sessionStorage);
    } catch {
      // Storage blocked by environment
    }
    try {
      if (globalThis.localStorage) list.push(globalThis.localStorage);
    } catch {
      // Storage blocked by environment
    }
  }
  return list;
}

export function validateAbsolutePath(
  rawPath: string,
  allowEmpty: boolean,
  label: string,
): string | null {
  const trimmed = rawPath.trim();
  if (!trimmed) {
    return allowEmpty ? null : `${label} is required.`;
  }
  if (!trimmed.startsWith('/')) {
    return `${label} must be an absolute path starting with "/".`;
  }
  if (trimmed.split('/').includes('..')) {
    return `${label} must not contain "..".`;
  }
  return null;
}

function hasSavedSecret(instance: PluginInstanceDto | undefined, secretName: string): boolean {
  return Boolean(instance?.secrets?.some((secret) => secret.name === secretName && secret.set));
}

export class SetupStore {
  readonly totalSteps = 6;
  currentStep = $state(0);
  isComplete = $state(false);
  isLoading = $state(false);
  lastError = $state('');
  dismissed = $state(false);

  data = $state<WizardData>(defaultWizardData());

  fshareValidated = $state(false);
  torboxValidated = $state(false);
  tmdbValidated = $state(false);
  tvdbValidated = $state(false);
  sonarrValidated = $state(false);
  radarrValidated = $state(false);
  jellyfinValidated = $state(false);

  fshareHasSavedPassword = $state(false);
  torboxHasSavedKey = $state(false);
  tmdbHasSavedKey = $state(false);
  tvdbHasSavedKey = $state(false);

  isDismissed(): boolean {
    for (const storage of getStorages()) {
      try {
        if (storage.getItem(SETUP_DISMISSED_KEY) === '1') {
          this.dismissed = true;
          return true;
        }
      } catch {
        // Ignore inaccessible storage
      }
    }
    this.dismissed = false;
    return false;
  }

  dismissSetup(): void {
    this.dismissed = true;
    for (const storage of getStorages()) {
      try {
        storage.setItem(SETUP_DISMISSED_KEY, '1');
      } catch {
        // Ignore quota / security errors
      }
    }
  }

  clearDismissed(): void {
    this.dismissed = false;
    for (const storage of getStorages()) {
      try {
        storage.removeItem(SETUP_DISMISSED_KEY);
      } catch {
        // Ignore storage errors
      }
    }
  }

  /**
   * Evaluates whether `/setup` should immediately redirect to `/`.
   *
   * Returns `true` ONLY when an administrator exists, at least one Fshare
   * account is already configured (`settingsStore.hasAccounts()`), and
   * `?reconfigure=1` was not requested. When `hasAccounts()` is `false`,
   * `/setup` stays open so it never bounces against `+layout.svelte`.
   */
  async checkStatus(options: CheckSetupOptions = {}): Promise<boolean> {
    this.isDismissed();
    if (options.reconfigure) {
      this.isComplete = false;
      return false;
    }
    try {
      const res = await get<SetupStatusResponse>('/api/setup/status');
      if (res.setup_needed) {
        this.isComplete = false;
        return false;
      }
      const hasAccounts = await settingsStore.hasAccounts();
      this.isComplete = hasAccounts;
      return hasAccounts;
    } catch {
      this.isComplete = false;
      return false;
    }
  }

  /** Preloads existing download/library settings and plugin flags from the server. */
  async loadCurrentConfig(): Promise<void> {
    const [downloadsRes, libraryRes, instancesRes] = await Promise.allSettled([
      get<Partial<DownloadSettingsPayload>>('/api/settings/downloads'),
      get<Partial<LibrarySettingsPayload>>('/api/settings/library'),
      get<PluginInstanceDto[]>('/api/plugin-instances'),
    ]);

    if (downloadsRes.status === 'fulfilled' && downloadsRes.value) {
      const dl = downloadsRes.value;
      if (typeof dl.download_root === 'string' && dl.download_root.trim()) {
        this.data.downloadPath = dl.download_root;
      }
      if (typeof dl.max_concurrent === 'number' && dl.max_concurrent >= 1) {
        this.data.maxConcurrent = dl.max_concurrent;
      }
      if (typeof dl.segments_per_file === 'number' && dl.segments_per_file >= 1) {
        this.data.segmentsPerFile = dl.segments_per_file;
      }
      if (typeof dl.max_reassign_kib === 'number' && dl.max_reassign_kib >= 64) {
        this.data.maxReassignKib = dl.max_reassign_kib;
      }
      if (typeof dl.auto_speed_up === 'boolean') {
        this.data.autoSpeedUp = dl.auto_speed_up;
      }
      if (dl.speed_limit_kib === null || typeof dl.speed_limit_kib === 'number') {
        this.data.speedLimitKib = dl.speed_limit_kib;
      }
    }

    if (libraryRes.status === 'fulfilled' && libraryRes.value) {
      const lib = libraryRes.value;
      if (typeof lib.movies_root === 'string') {
        this.data.moviesRoot = lib.movies_root;
      }
      if (typeof lib.series_root === 'string') {
        this.data.seriesRoot = lib.series_root;
      }
      if (typeof lib.link_kind === 'string' && VALID_LINK_KINDS.has(lib.link_kind)) {
        this.data.linkKind = lib.link_kind as LibraryLinkKind;
      }
      if (lib.symlink_real_base === null || typeof lib.symlink_real_base === 'string') {
        this.data.symlinkRealBase = lib.symlink_real_base;
      }
      if (typeof lib.auto_grab_enabled === 'boolean') {
        this.data.autoGrabEnabled = lib.auto_grab_enabled;
      }
    }

    if (instancesRes.status === 'fulfilled' && Array.isArray(instancesRes.value)) {
      const instances = instancesRes.value;
      const fshare = instances.find((inst) => inst.plugin === 'fshare');
      if (fshare) {
        const email = String(fshare.settings?.email ?? '').trim();
        if (email && !this.data.fshareEmail) {
          this.data.fshareEmail = email;
        }
        this.fshareHasSavedPassword = hasSavedSecret(fshare, 'password');
      }

      const torbox = instances.find((inst) => inst.plugin === 'torbox');
      if (torbox) {
        this.data.torboxEnabled = torbox.enabled;
        this.torboxHasSavedKey = hasSavedSecret(torbox, 'api_key');
      }

      const tmdb = instances.find((inst) => inst.plugin === 'tmdb');
      if (tmdb) {
        this.data.tmdbEnabled = tmdb.enabled;
        this.tmdbHasSavedKey = hasSavedSecret(tmdb, 'api_key');
      }

      const tvdb = instances.find((inst) => inst.plugin === 'tvdb');
      if (tvdb) {
        this.data.tvdbEnabled = tvdb.enabled;
        this.tvdbHasSavedKey = hasSavedSecret(tvdb, 'api_key');
      }
    }
  }

  validateStorageFields(): Record<string, string> {
    const errors: Record<string, string> = {};

    const downloadErr = validateAbsolutePath(this.data.downloadPath, false, 'Download path');
    if (downloadErr) errors.downloadPath = downloadErr;

    const moviesErr = validateAbsolutePath(this.data.moviesRoot, true, 'Movies root');
    if (moviesErr) errors.moviesRoot = moviesErr;

    const seriesErr = validateAbsolutePath(this.data.seriesRoot, true, 'Series root');
    if (seriesErr) errors.seriesRoot = seriesErr;

    const concurrent = Number(this.data.maxConcurrent);
    if (!Number.isInteger(concurrent) || concurrent < 1 || concurrent > 10) {
      errors.maxConcurrent = 'Max concurrent downloads must be an integer between 1 and 10.';
    }

    const segments = Number(this.data.segmentsPerFile);
    if (!Number.isInteger(segments) || segments < 1 || segments > 16) {
      errors.segmentsPerFile = 'Segments per file must be an integer between 1 and 16.';
    }

    if (!VALID_LINK_KINDS.has(this.data.linkKind)) {
      errors.linkKind = 'Placement mode must be move, hardlink, symlink, or copy.';
    }

    return errors;
  }

  async validateFshare(): Promise<boolean> {
    this.isLoading = true;
    this.lastError = '';
    try {
      const body: TestPluginSettings = {
        settings: { email: this.data.fshareEmail.trim() },
        secrets: { password: this.data.fsharePassword },
      };
      const check = await post<HealthCheckDto>('/api/plugins/fshare/test', body);
      if (check.healthy) {
        this.fshareValidated = true;
        toasts.success('Fshare account connected successfully.');
        return true;
      }
      this.fshareValidated = false;
      const msg = check.message || 'Invalid Fshare credentials.';
      this.lastError = msg;
      toasts.error(msg);
      return false;
    } catch (err) {
      this.fshareValidated = false;
      const msg = err instanceof Error ? err.message : 'Failed to connect to Fshare.';
      this.lastError = msg;
      toasts.error(msg);
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async testTorbox(): Promise<boolean> {
    this.isLoading = true;
    this.lastError = '';
    try {
      const key = this.data.torboxApiKey.trim();
      const body: TestPluginSettings = {
        settings: {},
        secrets: key ? { api_key: key } : {},
      };
      const check = await post<HealthCheckDto>('/api/plugins/torbox/test', body);
      if (check.healthy) {
        this.torboxValidated = true;
        toasts.success('Connected to TorBox.');
        return true;
      }
      this.torboxValidated = false;
      const msg = check.message || 'TorBox connection failed.';
      this.lastError = msg;
      toasts.error(msg);
      return false;
    } catch (err) {
      this.torboxValidated = false;
      const msg = err instanceof Error ? err.message : 'Failed to connect to TorBox.';
      this.lastError = msg;
      toasts.error(msg);
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async testTmdb(): Promise<boolean> {
    this.isLoading = true;
    this.lastError = '';
    try {
      const key = this.data.tmdbApiKey.trim();
      const body: TestPluginSettings = {
        settings: {},
        secrets: key ? { api_key: key } : {},
      };
      const check = await post<HealthCheckDto>('/api/plugins/tmdb/test', body);
      if (check.healthy) {
        this.tmdbValidated = true;
        toasts.success('Connected to TMDB.');
        return true;
      }
      this.tmdbValidated = false;
      const msg = check.message || 'TMDB connection failed.';
      this.lastError = msg;
      toasts.error(msg);
      return false;
    } catch (err) {
      this.tmdbValidated = false;
      const msg = err instanceof Error ? err.message : 'Failed to connect to TMDB.';
      this.lastError = msg;
      toasts.error(msg);
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async testTvdb(): Promise<boolean> {
    this.isLoading = true;
    this.lastError = '';
    try {
      const key = this.data.tvdbApiKey.trim();
      const body: TestPluginSettings = {
        settings: {},
        secrets: key ? { api_key: key } : {},
      };
      const check = await post<HealthCheckDto>('/api/plugins/tvdb/test', body);
      if (check.healthy) {
        this.tvdbValidated = true;
        toasts.success('Connected to TheTVDB.');
        return true;
      }
      this.tvdbValidated = false;
      const msg = check.message || 'TheTVDB connection failed.';
      this.lastError = msg;
      toasts.error(msg);
      return false;
    } catch (err) {
      this.tvdbValidated = false;
      const msg = err instanceof Error ? err.message : 'Failed to connect to TheTVDB.';
      this.lastError = msg;
      toasts.error(msg);
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async testSonarr(): Promise<boolean> {
    this.isLoading = true;
    try {
      const body: TestPluginSettings = {
        settings: { url: this.data.sonarrUrl.trim() },
        secrets: { api_key: this.data.sonarrApiKey.trim() },
      };
      const check = await post<HealthCheckDto>('/api/plugins/sonarr/test', body);
      if (check.healthy) {
        this.sonarrValidated = true;
        toasts.success('Connected to Sonarr.');
        return true;
      }
      toasts.error(check.message || 'Connection failed.');
      return false;
    } catch {
      toasts.error('Failed to connect to Sonarr.');
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async testRadarr(): Promise<boolean> {
    this.isLoading = true;
    try {
      const body: TestPluginSettings = {
        settings: { url: this.data.radarrUrl.trim() },
        secrets: { api_key: this.data.radarrApiKey.trim() },
      };
      const check = await post<HealthCheckDto>('/api/plugins/radarr/test', body);
      if (check.healthy) {
        this.radarrValidated = true;
        toasts.success('Connected to Radarr.');
        return true;
      }
      toasts.error(check.message || 'Connection failed.');
      return false;
    } catch {
      toasts.error('Failed to connect to Radarr.');
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async testJellyfin(): Promise<boolean> {
    this.isLoading = true;
    try {
      toasts.error('Jellyfin integration is not available in this build.');
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  private async upsertPluginInstance(
    existing: PluginInstanceDto[],
    spec: UpsertSpec,
  ): Promise<PluginInstanceDto> {
    const idx = existing.findIndex(
      (inst) => inst.plugin === spec.plugin && (spec.match ? spec.match(inst) : true),
    );
    if (idx >= 0) {
      const found = existing[idx];
      const body: UpdatePluginInstance = {
        name: spec.name || found.name,
        enabled: true,
        settings: { ...found.settings, ...spec.settings },
        secrets: spec.secrets,
      };
      const updated = await put<PluginInstanceDto>(
        `/api/plugin-instances/${encodeURIComponent(found.id)}`,
        body,
      );
      existing[idx] = updated;
      return updated;
    }

    const body: CreatePluginInstance = {
      plugin: spec.plugin,
      name: spec.name,
      enabled: true,
      settings: spec.settings,
      secrets: spec.secrets,
    };
    const created = await post<PluginInstanceDto>('/api/plugin-instances', body);
    existing.push(created);
    return created;
  }

  /**
   * Persists every entered integration and download/library settings section,
   * then reloads `settingsStore` so onboarding checks reflect the saved state.
   */
  async completeSetup(): Promise<boolean> {
    this.isLoading = true;
    this.lastError = '';

    const fieldErrors = this.validateStorageFields();
    const firstFieldError = Object.values(fieldErrors)[0];
    if (firstFieldError) {
      this.lastError = firstFieldError;
      this.isLoading = false;
      toasts.error(firstFieldError);
      return false;
    }

    try {
      const listed = await get<PluginInstanceDto[]>('/api/plugin-instances');
      const existing: PluginInstanceDto[] = Array.isArray(listed) ? [...listed] : [];

      const fshareEmail = this.data.fshareEmail.trim();
      const fsharePassword = this.data.fsharePassword;
      if (fshareEmail) {
        const matchFshare = (inst: PluginInstanceDto) =>
          String(inst.settings?.email ?? '')
            .trim()
            .toLowerCase() === fshareEmail.toLowerCase() ||
          inst.name.trim().toLowerCase() === fshareEmail.toLowerCase();
        const existingFshare = existing.find(
          (inst) => inst.plugin === 'fshare' && matchFshare(inst),
        );
        if (!fsharePassword && !hasSavedSecret(existingFshare, 'password')) {
          throw new Error('Fshare password is required when an Fshare email is entered.');
        }
        await this.upsertPluginInstance(existing, {
          plugin: 'fshare',
          name: fshareEmail.slice(0, 64),
          match: matchFshare,
          settings: { email: fshareEmail },
          secrets: fsharePassword ? { password: fsharePassword } : {},
        });
      }

      if (this.data.torboxEnabled) {
        const torboxKey = this.data.torboxApiKey.trim();
        const existingTorbox = existing.find((inst) => inst.plugin === 'torbox');
        if (!torboxKey && !hasSavedSecret(existingTorbox, 'api_key')) {
          throw new Error('TorBox API key is required when TorBox is enabled.');
        }
        await this.upsertPluginInstance(existing, {
          plugin: 'torbox',
          name: 'TorBox',
          settings: {},
          secrets: torboxKey ? { api_key: torboxKey } : {},
        });
      }

      if (this.data.tmdbEnabled) {
        const tmdbKey = this.data.tmdbApiKey.trim();
        await this.upsertPluginInstance(existing, {
          plugin: 'tmdb',
          name: 'TMDB',
          settings: {},
          secrets: tmdbKey ? { api_key: tmdbKey } : {},
        });
      }

      if (this.data.tvdbEnabled) {
        const tvdbKey = this.data.tvdbApiKey.trim();
        await this.upsertPluginInstance(existing, {
          plugin: 'tvdb',
          name: 'TVDB',
          settings: {},
          secrets: tvdbKey ? { api_key: tvdbKey } : {},
        });
      }

      if (this.data.sonarrEnabled && this.data.sonarrUrl.trim() && this.data.sonarrApiKey.trim()) {
        await this.upsertPluginInstance(existing, {
          plugin: 'sonarr',
          name: 'Sonarr',
          settings: { url: this.data.sonarrUrl.trim() },
          secrets: { api_key: this.data.sonarrApiKey.trim() },
        });
      }

      if (this.data.radarrEnabled && this.data.radarrUrl.trim() && this.data.radarrApiKey.trim()) {
        await this.upsertPluginInstance(existing, {
          plugin: 'radarr',
          name: 'Radarr',
          settings: { url: this.data.radarrUrl.trim() },
          secrets: { api_key: this.data.radarrApiKey.trim() },
        });
      }

      const downloadsBody: DownloadSettingsPayload = {
        download_root: this.data.downloadPath.trim(),
        max_concurrent: Number(this.data.maxConcurrent),
        speed_limit_kib: this.data.speedLimitKib,
        segments_per_file: Number(this.data.segmentsPerFile),
        max_reassign_kib: Number(this.data.maxReassignKib),
        auto_speed_up: Boolean(this.data.autoSpeedUp),
      };
      await put('/api/settings/downloads', downloadsBody);

      const libraryBody: LibrarySettingsPayload = {
        movies_root: this.data.moviesRoot.trim(),
        series_root: this.data.seriesRoot.trim(),
        link_kind: this.data.linkKind,
        symlink_real_base: this.data.symlinkRealBase,
        auto_grab_enabled: this.data.autoGrabEnabled,
      };
      await put('/api/settings/library', libraryBody);

      await Promise.all([settingsStore.fetchSettings(), settingsStore.fetchAccounts()]);

      const hasFshareAccount = existing.some((inst) => inst.plugin === 'fshare' && inst.enabled);
      if (hasFshareAccount) {
        this.clearDismissed();
      } else {
        this.dismissSetup();
      }

      this.isComplete = true;
      toasts.success('Setup completed successfully.');
      return true;
    } catch (err) {
      this.isComplete = false;
      const msg = err instanceof Error ? err.message : 'Failed to complete setup.';
      this.lastError = msg;
      toasts.error(msg);
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  nextStep() {
    if (this.currentStep < this.totalSteps - 1) this.currentStep++;
  }

  prevStep() {
    if (this.currentStep > 0) this.currentStep--;
  }

  goToStep(step: number) {
    if (Number.isInteger(step) && step >= 0 && step < this.totalSteps) {
      this.currentStep = step;
    }
  }

  reset() {
    this.currentStep = 0;
    this.isComplete = false;
    this.isLoading = false;
    this.lastError = '';
    this.data = defaultWizardData();
    this.fshareValidated = false;
    this.torboxValidated = false;
    this.tmdbValidated = false;
    this.tvdbValidated = false;
    this.sonarrValidated = false;
    this.radarrValidated = false;
    this.jellyfinValidated = false;
    this.fshareHasSavedPassword = false;
    this.torboxHasSavedKey = false;
    this.tmdbHasSavedKey = false;
    this.tvdbHasSavedKey = false;
  }
}

export const setupStore = new SetupStore();
