<script lang="ts">
  import { get } from 'svelte/store';
  import {
    systemStore,
    sonarrSettings,
    radarrSettings,
    type SonarrSettings,
    type RadarrSettings,
    type IntegrationStatusState,
  } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';
  import IntegrationCards from '$lib/components/settings/IntegrationCards.svelte';
  import type { LibraryOverview } from '$lib/stores/arr';

  interface Props {
    integrationStatusValue: IntegrationStatusState;
    libraryOverview: LibraryOverview | null;
    indexerApiKey: string;
  }
  let { integrationStatusValue, libraryOverview, indexerApiKey = $bindable() }: Props = $props();

  let showIndexerApiKey = $state(false);
  let showSonarrApiKey = $state(false);
  let showRadarrApiKey = $state(false);
  let testingSonarr = $state(false);
  let testingRadarr = $state(false);
  let savingSonarr = $state(false);
  let savingRadarr = $state(false);
  let sonarrUrl = $state('http://localhost:8989');
  let sonarrApiKey = $state('');
  let sonarrAutoImport = $state(true);
  let radarrUrl = $state('http://localhost:7878');
  let radarrApiKey = $state('');
  let radarrAutoImport = $state(true);
  let savedSonarrUrl = $state('');
  let savedSonarrApiKey = $state('');
  let savedRadarrUrl = $state('');
  let savedRadarrApiKey = $state('');
  let sonarrChangedElsewhere = $state(false);
  let radarrChangedElsewhere = $state(false);

  // Track whether initial hydration from stores has happened; until then, store
  // changes are the initial load, not "changed elsewhere".
  let sonarrHydrated = $state(false);
  let radarrHydrated = $state(false);

  $effect(() => {
    const s = $sonarrSettings;
    if (!sonarrHydrated) {
      sonarrUrl = savedSonarrUrl = s.url;
      sonarrApiKey = savedSonarrApiKey = s.api_key;
      sonarrAutoImport = s.auto_import;
      sonarrHydrated = true;
      return;
    }
    if (s.url !== savedSonarrUrl || s.api_key !== savedSonarrApiKey) {
      if (sonarrUrl !== savedSonarrUrl || sonarrApiKey !== savedSonarrApiKey)
        sonarrChangedElsewhere = true;
      else {
        sonarrUrl = savedSonarrUrl = s.url;
        sonarrApiKey = savedSonarrApiKey = s.api_key;
        sonarrAutoImport = s.auto_import;
      }
    }
  });

  $effect(() => {
    const r = $radarrSettings;
    if (!radarrHydrated) {
      radarrUrl = savedRadarrUrl = r.url;
      radarrApiKey = savedRadarrApiKey = r.api_key;
      radarrAutoImport = r.auto_import;
      radarrHydrated = true;
      return;
    }
    if (r.url !== savedRadarrUrl || r.api_key !== savedRadarrApiKey) {
      if (radarrUrl !== savedRadarrUrl || radarrApiKey !== savedRadarrApiKey)
        radarrChangedElsewhere = true;
      else {
        radarrUrl = savedRadarrUrl = r.url;
        radarrApiKey = savedRadarrApiKey = r.api_key;
        radarrAutoImport = r.auto_import;
      }
    }
  });

  function resetSonarrForm(settings: SonarrSettings = get(sonarrSettings)) {
    sonarrUrl = savedSonarrUrl = settings.url;
    sonarrApiKey = savedSonarrApiKey = settings.api_key;
    sonarrAutoImport = settings.auto_import;
    sonarrChangedElsewhere = false;
  }
  function resetRadarrForm(settings: RadarrSettings = get(radarrSettings)) {
    radarrUrl = savedRadarrUrl = settings.url;
    radarrApiKey = savedRadarrApiKey = settings.api_key;
    radarrAutoImport = settings.auto_import;
    radarrChangedElsewhere = false;
  }

  async function regenerateIndexerKey() {
    const key = await systemStore.generateIndexerApiKey();
    if (key) {
      indexerApiKey = key;
      toasts.success('New API key generated');
    } else {
      toasts.error('Failed to generate API key');
    }
  }

  async function saveSonarr() {
    savingSonarr = true;
    const result = await systemStore.saveSonarrSettings({
      enabled: true,
      url: sonarrUrl,
      api_key: sonarrApiKey,
      auto_import: sonarrAutoImport,
    });
    savingSonarr = false;
    if (result.success) resetSonarrForm();
    const message =
      result.message ||
      (result.success ? 'Sonarr settings saved.' : 'Failed to save Sonarr settings.');
    if (result.success) toasts.success(message);
    else toasts.error(message);
  }
  async function testSonarr() {
    testingSonarr = true;
    const result = await systemStore.testSonarrConnection({
      enabled: true,
      url: sonarrUrl,
      api_key: sonarrApiKey,
      auto_import: sonarrAutoImport,
    });
    const message =
      result.message ||
      (result.success ? 'Sonarr connection successful.' : 'Sonarr connection failed.');
    if (result.success) toasts.success(message);
    else toasts.error(message);
    testingSonarr = false;
  }
  async function saveRadarr() {
    savingRadarr = true;
    const result = await systemStore.saveRadarrSettings({
      enabled: true,
      url: radarrUrl,
      api_key: radarrApiKey,
      auto_import: radarrAutoImport,
    });
    savingRadarr = false;
    if (result.success) resetRadarrForm();
    const message =
      result.message ||
      (result.success ? 'Radarr settings saved.' : 'Failed to save Radarr settings.');
    if (result.success) toasts.success(message);
    else toasts.error(message);
  }
  async function testRadarr() {
    testingRadarr = true;
    const result = await systemStore.testRadarrConnection({
      enabled: true,
      url: radarrUrl,
      api_key: radarrApiKey,
      auto_import: radarrAutoImport,
    });
    const message =
      result.message ||
      (result.success ? 'Radarr connection successful.' : 'Radarr connection failed.');
    if (result.success) toasts.success(message);
    else toasts.error(message);
    testingRadarr = false;
  }

  async function copyValue(value: string, label: string) {
    if (await copyToClipboard(value)) toasts.success(`${label} copied to clipboard`);
    else toasts.error('Failed to copy to clipboard');
  }
</script>

<IntegrationCards
  bind:indexerApiKey
  {showIndexerApiKey}
  bind:sonarrUrl
  bind:sonarrApiKey
  sonarrStatus={integrationStatusValue.sonarr}
  sonarrTesting={testingSonarr}
  radarrStatus={integrationStatusValue.radarr}
  radarrTesting={testingRadarr}
  sonarrSaving={savingSonarr}
  {sonarrChangedElsewhere}
  bind:radarrUrl
  bind:radarrApiKey
  radarrSaving={savingRadarr}
  {radarrChangedElsewhere}
  {libraryOverview}
  {showSonarrApiKey}
  {showRadarrApiKey}
  onToggleIndexerKey={() => (showIndexerApiKey = !showIndexerApiKey)}
  onToggleSonarrKey={() => (showSonarrApiKey = !showSonarrApiKey)}
  onToggleRadarrKey={() => (showRadarrApiKey = !showRadarrApiKey)}
  onCopy={copyValue}
  onGenerateKey={regenerateIndexerKey}
  onTestSonarr={testSonarr}
  onSaveSonarr={saveSonarr}
  onReloadSonarr={() => resetSonarrForm()}
  onTestRadarr={testRadarr}
  onSaveRadarr={saveRadarr}
  onReloadRadarr={() => resetRadarrForm()}
/>
