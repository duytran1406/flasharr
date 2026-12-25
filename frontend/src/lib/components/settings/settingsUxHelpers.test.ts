import { describe, expect, it } from 'vitest';
import {
  ALERT_TRIGGER_SPECS,
  SEEDING_PRESETS,
  doctorImpactForCheck,
  doctorStatusLabel,
  extractAlertTriggers,
  formatSeedDuration,
  isAlertPlugin,
  isTriggerFieldName,
  matchingSeedingPresetId,
} from './settingsUxHelpers';

describe('settingsUxHelpers', () => {
  describe('System Doctor plain-English impact mapping', () => {
    it('maps status codes to human severity labels', () => {
      expect(doctorStatusLabel('OK')).toBe('Healthy');
      expect(doctorStatusLabel('WARN')).toBe('Advisory');
      expect(doctorStatusLabel('FAIL')).toBe('Action Needed');
    });

    it('explains hardlink topology impact and provides Download Config quick action on warning', () => {
      const warn = doctorImpactForCheck('hardlink-topology', 'WARN');
      expect(warn.whyItMatters).toContain('2× disk space');
      expect(warn.action).toEqual({
        label: 'Open Download Config',
        href: '/settings',
        tab: 'download',
        icon: 'folder_open',
      });

      const ok = doctorImpactForCheck('hardlink-topology', 'OK');
      expect(ok.whyItMatters).toContain('share a mount');
      expect(ok.whyItMatters).toContain('does not confirm');
      expect(ok.whyItMatters).not.toContain('zero-byte');
      expect(ok.action).toBeUndefined();
    });

    it('explains SQLite WAL safety and library root folder checks', () => {
      const walFail = doctorImpactForCheck('sqlite-wal-fs', 'FAIL');
      expect(walFail.whyItMatters).toContain('NFS or SMB');

      const movieWarn = doctorImpactForCheck('root-movies', 'WARN');
      expect(movieWarn.action?.href).toBe('/arr/settings');

      const dubbingOk = doctorImpactForCheck('providers-dubbing', 'OK');
      expect(dubbingOk.action).toBeUndefined();

      const dubbingWarn = doctorImpactForCheck('providers-dubbing', 'WARN');
      expect(dubbingWarn.action).toEqual({
        label: 'Open Integrations',
        href: '/settings',
        tab: 'integrations',
        icon: 'hub',
      });
    });
  });

  describe('Outbound push notification trigger helpers', () => {
    it('identifies alert plugin slugs and trigger field names', () => {
      expect(isAlertPlugin('discord')).toBe(true);
      expect(isAlertPlugin('telegram')).toBe(true);
      expect(isAlertPlugin('ntfy')).toBe(true);
      expect(isAlertPlugin('webhook')).toBe(true);
      expect(isAlertPlugin('jellyfin')).toBe(false);

      expect(isTriggerFieldName('on_grab')).toBe(true);
      expect(isTriggerFieldName('on_provider_degraded')).toBe(true);
      expect(isTriggerFieldName('webhook_url')).toBe(false);
    });

    it('extracts active triggers from saved boolean settings and honors backend defaults when absent', () => {
      // Explicit empty object -> backend AlertTriggers::default() (4 triggers on, on_grab false)
      expect(extractAlertTriggers({}).map((t) => t.key)).toEqual([
        'on_import',
        'on_upgrade',
        'on_failure',
        'on_provider_degraded',
      ]);

      // All 5 explicitly false -> empty array (triggers warning badge in UI)
      expect(
        extractAlertTriggers({
          on_grab: false,
          on_import: false,
          on_upgrade: false,
          on_failure: false,
          on_provider_degraded: false,
        }),
      ).toEqual([]);

      // Specific subset enabled
      expect(
        extractAlertTriggers({
          on_grab: true,
          on_import: true,
          on_upgrade: false,
          on_failure: true,
          on_provider_degraded: false,
        }).map((t) => t.shortLabel),
      ).toEqual(['On Grab', 'On Import', 'On Failure']);

      expect(ALERT_TRIGGER_SPECS).toHaveLength(5);
    });
  });

  describe('BitTorrent seeding presets and human duration formatter', () => {
    it('matches 1-click seeding presets accurately', () => {
      expect(SEEDING_PRESETS).toHaveLength(3);
      expect(matchingSeedingPresetId(0, 0, true)).toBe('stop_on_import');
      expect(matchingSeedingPresetId(1.0, 0, true)).toBe('community_1x');
      expect(matchingSeedingPresetId(1.5, 2880, true)).toBe('private_safe');
      expect(matchingSeedingPresetId(2.5, 180, true)).toBeNull();
      expect(matchingSeedingPresetId(1.0, 0, false)).toBeNull();
    });

    it('formats minutes into plain-English durations', () => {
      expect(formatSeedDuration(0)).toBe('No time cap — seeds until target ratio is met');
      expect(formatSeedDuration(45)).toBe('45 min max');
      expect(formatSeedDuration(60)).toBe('1 hour max');
      expect(formatSeedDuration(180)).toBe('3 hours max');
      expect(formatSeedDuration(150)).toBe('2h 30m max');
      expect(formatSeedDuration(1440)).toBe('24 hours (1 day) max');
      expect(formatSeedDuration(2880)).toBe('48 hours (2 days) max');
    });
  });
});
