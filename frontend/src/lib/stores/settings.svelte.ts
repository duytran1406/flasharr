/**
 * Settings sections on the new API. M1 has one section, `general`.
 *
 * Changes made elsewhere (another tab, another browser) arrive as `settings`
 * events and reload the section; nothing is polled.
 */

import { get, put } from '$lib/api/client';
import { fieldErrorsOf, type FieldErrors } from '$lib/api/fieldErrors';
import type { GeneralSettingsDto } from '$lib/api/generated/GeneralSettingsDto';
import { realtime, type TopicHandlers } from '$lib/api/socket';

/** The part of the realtime socket the stores use; tests pass a fake. */
export interface Subscriber {
  subscribe(topic: string, handlers: TopicHandlers): () => void;
}

export class SettingsStore {
  general = $state<GeneralSettingsDto | null>(null);
  private stopFeed: (() => void) | null = null;

  /** Follows `settings` events while the user is logged in. */
  start(socket: Subscriber = realtime()): void {
    if (this.stopFeed) return;
    const reload = () => {
      if (this.general) void this.loadGeneral().catch(() => {});
    };
    this.stopFeed = socket.subscribe('settings', {
      onEvents: (items) => {
        const touched = items.some(
          (item) => item.event.kind === 'settings_changed' && item.event.section === 'general',
        );
        if (touched) reload();
      },
      onResync: reload,
    });
  }

  stop(): void {
    this.stopFeed?.();
    this.stopFeed = null;
    this.general = null;
  }

  async loadGeneral(): Promise<GeneralSettingsDto> {
    const value = await get<GeneralSettingsDto>('/api/settings/general');
    this.general = value;
    return value;
  }

  /** Saves the section. Returns field errors for a `422`, or `null` when saved. */
  async saveGeneral(value: GeneralSettingsDto): Promise<FieldErrors | null> {
    try {
      this.general = await put<GeneralSettingsDto>('/api/settings/general', value);
      return null;
    } catch (error) {
      const fields = fieldErrorsOf(error);
      if (fields) return fields;
      throw error;
    }
  }
}

export const settingsStore = new SettingsStore();
