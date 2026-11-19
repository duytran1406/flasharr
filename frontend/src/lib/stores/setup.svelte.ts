/**
 * Setup Wizard Store (M9-10d, Svelte 5 Runes).
 *
 * Rewired to v2 API:
 * - GET /api/setup/status → {setup_needed} (complete = !setup_needed)
 * - POST /api/setup {username, password} → admin creation only
 * - Integration tests go through /api/plugins/:plugin/test
 * - completeSetup is a stub: v2 setup creates only the admin account;
 *   integrations are added post-setup via the plugin-instances surface.
 */

import { get, post } from '$lib/api/client';
import type { SetupStatusResponse } from '$lib/api/generated/SetupStatusResponse';
import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
import type { TestPluginSettings } from '$lib/api/generated/TestPluginSettings';
import { toasts } from './toasts';

interface WizardData {
  fshareEmail: string;
  fsharePassword: string;
  downloadPath: string;
  maxConcurrent: number;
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

class SetupStore {
  currentStep = $state(0);
  isComplete = $state(false);
  isLoading = $state(false);

  data = $state<WizardData>({
    fshareEmail: '', fsharePassword: '', downloadPath: '/downloads', maxConcurrent: 3,
    sonarrEnabled: false, sonarrUrl: 'http://localhost:8989', sonarrApiKey: '',
    radarrEnabled: false, radarrUrl: 'http://localhost:7878', radarrApiKey: '',
    jellyfinEnabled: false, jellyfinUrl: 'http://localhost:8096', jellyfinApiKey: '',
  });

  fshareValidated = $state(false);
  sonarrValidated = $state(false);
  radarrValidated = $state(false);
  jellyfinValidated = $state(false);

  async checkStatus(): Promise<boolean> {
    try {
      const res = await get<SetupStatusResponse>('/api/setup/status');
      this.isComplete = !res.setup_needed;
      return this.isComplete;
    } catch {
      return false;
    }
  }

  async validateFshare(): Promise<boolean> {
    this.isLoading = true;
    try {
      const body: TestPluginSettings = {
        settings: { email: this.data.fshareEmail },
        secrets: { password: this.data.fsharePassword },
      };
      const check = await post<HealthCheckDto>('/api/plugins/fshare/test', body);
      if (check.healthy) {
        this.fshareValidated = true;
        toasts.success('FShare account connected successfully!');
        return true;
      }
      toasts.error(check.message || 'Invalid credentials');
      return false;
    } catch {
      toasts.error('Failed to connect to FShare');
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async testSonarr(): Promise<boolean> {
    this.isLoading = true;
    try {
      const body: TestPluginSettings = {
        settings: { url: this.data.sonarrUrl }, secrets: { api_key: this.data.sonarrApiKey },
      };
      const check = await post<HealthCheckDto>('/api/plugins/sonarr/test', body);
      if (check.healthy) {
        this.sonarrValidated = true;
        toasts.success('Connected to Sonarr');
        return true;
      }
      toasts.error(check.message || 'Connection failed');
      return false;
    } catch {
      toasts.error('Failed to connect to Sonarr');
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async testRadarr(): Promise<boolean> {
    this.isLoading = true;
    try {
      const body: TestPluginSettings = {
        settings: { url: this.data.radarrUrl }, secrets: { api_key: this.data.radarrApiKey },
      };
      const check = await post<HealthCheckDto>('/api/plugins/radarr/test', body);
      if (check.healthy) {
        this.radarrValidated = true;
        toasts.success('Connected to Radarr');
        return true;
      }
      toasts.error(check.message || 'Connection failed');
      return false;
    } catch {
      toasts.error('Failed to connect to Radarr');
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  /** Jellyfin has no v2 plugin — stub returns false with a toast. */
  async testJellyfin(): Promise<boolean> {
    this.isLoading = true;
    try {
      toasts.error('Jellyfin integration is not available in this build.');
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  async completeSetup(): Promise<boolean> {
    this.isLoading = true;
    try {
      this.isComplete = true;
      toasts.success('Setup completed. Add integrations from Settings.');
      return true;
    } catch {
      toasts.error('Failed to complete setup');
      return false;
    } finally {
      this.isLoading = false;
    }
  }

  nextStep() { if (this.currentStep < 4) this.currentStep++; }
  prevStep() { if (this.currentStep > 0) this.currentStep--; }
  goToStep(step: number) { if (step >= 0 && step <= 4) this.currentStep = step; }

  reset() {
    this.currentStep = 0;
    this.isComplete = false;
    this.fshareValidated = false;
    this.sonarrValidated = false;
    this.radarrValidated = false;
    this.jellyfinValidated = false;
  }
}

export const setupStore = new SetupStore();
