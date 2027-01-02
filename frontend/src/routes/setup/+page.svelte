<!-- Lucian UX/UI Prompt #042 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#042 -->
<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  import {
    ArrowLeft,
    ArrowRight,
    ArrowRightLeft,
    CircleAlert,
    CircleCheckBig,
    Download,
    Film,
    FolderOpen,
    Folders,
    Gauge,
    Globe,
    Puzzle,
    Rocket,
    ShieldCheck,
    Tv,
    User,
  } from 'lucide-svelte';
  import { onMount, tick } from 'svelte';
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { Badge, Button, Switch } from '@media-set/core-ui';
  import { ui } from '$lib/stores/ui.svelte';
  import { SetupStore, type LibraryLinkKind } from '$lib/stores/setup.svelte';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { systemStore } from '$lib/stores/system';
  import { accountStore } from '$lib/stores/account.svelte';
  import { settingsStore } from '$lib/stores/settings';
  import SetupProgressTracker, {
    type SetupStep,
  } from '$lib/components/setup/SetupProgressTracker.svelte';
  import MigrationTab from '$lib/components/settings/tabs/MigrationTab.svelte';

  // Unsaved credentials and verification results belong to this visit only.
  const setupStore = new SetupStore();
  const providers = [
    {
      id: 'torbox',
      name: 'TorBox',
      heading: 'TorBox debrid',
      description: 'Cached torrent debrid fallback and high-speed HTTP link resolution.',
      label: 'TorBox API key',
      placeholder: 'Enter TorBox API key',
      test: () => setupStore.testTorbox(),
    },
    {
      id: 'tmdb',
      name: 'TMDB',
      heading: 'TMDB metadata',
      description: 'Movie & TV trending discovery, posters, and release calendars.',
      label: 'TMDB v3 API key (optional if TMDB_API_KEY is set)',
      placeholder: 'Leave empty to use TMDB_API_KEY',
      test: () => setupStore.testTmdb(),
    },
    {
      id: 'tvdb',
      name: 'TheTVDB',
      heading: 'TheTVDB metadata',
      description: 'Series & anime episode numbering and season metadata.',
      label: 'TVDB v4 API key (optional if TVDB_API_KEY is set)',
      placeholder: 'Leave empty to use TVDB_API_KEY',
      test: () => setupStore.testTvdb(),
    },
  ] as const;
  type Provider = (typeof providers)[number];
  let currentStep = $derived(setupStore.currentStep);
  let isLoading = $derived(setupStore.isLoading);
  let isReconfigure = $derived(
    $page.url.searchParams.get('reconfigure') === '1' ||
      $page.url.searchParams.get('reconfigure') === 'true',
  );

  let ready = $state(false);
  let emailError = $state('');
  let passwordError = $state('');
  let validationError = $state('');
  let storageErrors = $state<Record<string, string>>({});
  let providerError = $state<Provider['id'] | null>(null);
  let integrationError = $state('');
  let saveError = $state('');

  let direction = $state(1);
  let lastStep = -1;
  let setupPanel: HTMLElement;
  $effect(() => {
    if (ready && !ui.showIntro && currentStep !== lastStep) {
      direction = currentStep > lastStep ? 1 : -1;
      lastStep = currentStep;
      saveError = '';
      setupPanel.scrollTop = 0;
      setupPanel.querySelector('h1')?.focus({ preventScroll: true });
    }
  });

  const steps: SetupStep[] = [
    { id: 0, title: 'Welcome' },
    { id: 1, title: 'Fshare VIP' },
    { id: 2, title: 'Storage' },
    { id: 3, title: 'Providers' },
    { id: 4, title: 'Import & scan' },
    { id: 5, title: 'Review' },
  ];

  const linkKindOptions: Array<{ value: LibraryLinkKind; label: string }> = [
    { value: 'hardlink', label: 'Hardlink (requires shared mount)' },
    { value: 'move', label: 'Move (relocate HTTP downloads into library)' },
    { value: 'copy', label: 'Copy (duplicate into library root)' },
    { value: 'symlink', label: 'Symlink (symbolic reference)' },
  ];

  function activateAppStores() {
    downloadStore.initWebSocket();
    systemStore.initIntegrationStatusSync();
    void systemStore.refreshIntegrationState().catch(() => {});
    void settingsStore.fetchSettings().catch(() => {});
    void accountStore.load().catch(() => {});
    void downloadStore.fetchAll().catch(() => {});
  }

  onMount(async () => {
    if (await setupStore.checkStatus({ reconfigure: isReconfigure })) {
      await goto(resolve('/'));
      return;
    }
    await setupStore.loadCurrentConfig();
    const rawStep = $page.url.searchParams.get('step');
    if (rawStep && /^\d+$/.test(rawStep)) setupStore.goToStep(Number(rawStep));
    ready = true;
  });

  function isValidEmail(email: string): boolean {
    return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email);
  }

  async function handleSkipSetup() {
    setupStore.dismissSetup();
    ui.finishIntro();
    activateAppStores();
    await goto(resolve('/'));
  }

  function handleSkipFshareStep() {
    emailError = '';
    passwordError = '';
    validationError = '';
    setupStore.data.fshareEmail = '';
    setupStore.data.fsharePassword = '';
    setupStore.fshareValidated = false;
    setupStore.nextStep();
  }

  async function focusInvalidField() {
    await tick();
    setupPanel.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
  }

  async function handleFshareNext() {
    emailError = '';
    passwordError = '';
    validationError = '';

    const email = setupStore.data.fshareEmail.trim();
    if (!email) {
      emailError = 'Enter your Fshare email address, or choose Skip Fshare.';
      return focusInvalidField();
    }
    if (!isValidEmail(email)) {
      emailError = 'Enter a valid email address (for example vip@example.com).';
      return focusInvalidField();
    }
    if (!setupStore.data.fsharePassword && !setupStore.fshareHasSavedPassword) {
      passwordError = 'Enter your Fshare password to verify credentials.';
      return focusInvalidField();
    }
    if (!setupStore.data.fsharePassword && setupStore.fshareHasSavedPassword) {
      setupStore.nextStep();
      return;
    }
    if (await setupStore.validateFshare()) {
      setupStore.nextStep();
    } else {
      validationError =
        setupStore.lastError ||
        'Fshare rejected these credentials. Verify your email and password.';
    }
  }

  function handleStorageNext() {
    storageErrors = setupStore.validateStorageFields();
    if (Object.keys(storageErrors).length > 0) return focusInvalidField();
    setupStore.nextStep();
  }

  function skipProviders() {
    for (const { id } of providers) {
      setupStore.data[`${id}Enabled`] = false;
      setupStore.data[`${id}ApiKey`] = '';
      setupStore[`${id}Validated`] = false;
    }
    providerError = null;
    setupStore.nextStep();
  }

  async function verifyProvider(provider: Provider) {
    providerError = null;
    if (await provider.test()) return true;
    providerError = provider.id;
    integrationError =
      setupStore.lastError || `${provider.name} verification failed. Check the API key.`;
    await focusInvalidField();
    return false;
  }

  async function handleProvidersNext() {
    for (const provider of providers) {
      const { id } = provider;
      if (!setupStore.data[`${id}Enabled`]) continue;
      const key = setupStore.data[`${id}ApiKey`].trim();
      if (id === 'torbox' && !key && !setupStore.torboxHasSavedKey) {
        providerError = id;
        integrationError = 'Enter a TorBox API key or disable TorBox before continuing.';
        return focusInvalidField();
      }
      if (key && !setupStore[`${id}Validated`] && !(await verifyProvider(provider))) return;
    }
    setupStore.nextStep();
  }

  async function handleComplete() {
    if (await setupStore.completeSetup()) {
      ui.finishIntro();
      activateAppStores();
      await goto(resolve('/'));
    } else {
      saveError = setupStore.lastError;
    }
  }
</script>

<svelte:head>
  <title>Setup Wizard - Flasharr</title>
</svelte:head>

<div class="setup-viewport" class:visible={!ui.showIntro && ready}>
  <div class="setup-topbar">
    <SetupProgressTracker
      {steps}
      {currentStep}
      allowJumpAhead={isReconfigure}
      disabled={isLoading}
      onStepClick={(step) => setupStore.goToStep(step)}
    />
    <Button variant="ghost" size="sm" onclick={handleSkipSetup} disabled={isLoading}>
      {isReconfigure ? 'Return to app' : 'Skip for now'}
    </Button>
  </div>

  <main class="setup-panel glass-panel" class:wide={currentStep === 4} bind:this={setupPanel}>
    {#key currentStep}
      <div class="u042-pane" style="--d: {direction}">
        {#if currentStep === 0}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <img src="/images/flasharr_logo.png" width="48" height="48" alt="" />
              </div>
              <div>
                <h1 tabindex="-1">Configure Flasharr</h1>
                <p>
                  Choose where to store downloads and how to organize your library. You can change
                  these choices in Settings.
                </p>
              </div>
            </div>

            <ul class="setup-outline">
              <li>
                <Gauge size={22} aria-hidden="true" />
                <div>
                  <h2>Downloads</h2>
                  <p>
                    Connect Fshare VIP or TorBox, or skip this step for BitTorrent and direct links.
                  </p>
                </div>
              </li>
              <li>
                <Folders size={22} aria-hidden="true" />
                <div>
                  <h2>Library folders</h2>
                  <p>
                    Choose a placement method for movies and series: hardlink, move, copy or
                    symlink.
                  </p>
                </div>
              </li>
              <li>
                <Globe size={22} aria-hidden="true" />
                <div>
                  <h2>Metadata and imports</h2>
                  <p>
                    Connect TMDB or TheTVDB, scan your folders or import from Sonarr and Radarr.
                  </p>
                </div>
              </li>
            </ul>

            <div class="action-bar">
              <Button variant="primary" onclick={() => setupStore.nextStep()}>
                Begin setup
                <ArrowRight size={24} class="shrink-0" aria-hidden="true" />
              </Button>
            </div>
          </div>
        {/if}

        {#if currentStep === 1}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <ShieldCheck size={24} class="shrink-0" aria-hidden="true" />
              </div>
              <div>
                <h1 tabindex="-1">Fshare VIP account</h1>
                <p>
                  Sign in for Fshare VIP downloads. Skip this step if you only use TorBox or
                  BitTorrent.
                </p>
              </div>
            </div>

            <div class="form-stack">
              <div class="field-group">
                <label for="setup-fshare-email">Email address</label>
                <input
                  id="setup-fshare-email"
                  name="email"
                  type="email"
                  autocomplete="email"
                  class="cui-field field-input"
                  class:invalid={!!emailError}
                  bind:value={setupStore.data.fshareEmail}
                  oninput={() => {
                    emailError = '';
                    validationError = '';
                    setupStore.fshareValidated = false;
                  }}
                  placeholder="vip.member@example.com"
                  disabled={isLoading}
                  aria-invalid={!!emailError}
                  aria-describedby={emailError ? 'setup-fshare-email-error' : undefined}
                />
                {#if emailError}
                  <span id="setup-fshare-email-error" class="field-error" role="alert">
                    {emailError}
                  </span>
                {/if}
              </div>

              <div class="field-group">
                <label for="setup-fshare-password">Password</label>
                <input
                  id="setup-fshare-password"
                  name="password"
                  type="password"
                  autocomplete="current-password"
                  class="cui-field field-input"
                  class:invalid={!!passwordError}
                  bind:value={setupStore.data.fsharePassword}
                  oninput={() => {
                    passwordError = '';
                    validationError = '';
                    setupStore.fshareValidated = false;
                  }}
                  placeholder={setupStore.fshareHasSavedPassword
                    ? 'Saved on server - leave blank to keep current password'
                    : 'Enter your Fshare password'}
                  disabled={isLoading}
                  aria-invalid={!!passwordError}
                  aria-describedby={passwordError ? 'setup-fshare-password-error' : undefined}
                />
                {#if passwordError}
                  <span id="setup-fshare-password-error" class="field-error" role="alert">
                    {passwordError}
                  </span>
                {/if}
              </div>

              {#if validationError}
                <div class="alert-banner" role="alert">
                  <CircleAlert
                    size={24}
                    color="var(--cui-danger)"
                    class="shrink-0"
                    aria-hidden="true"
                  />
                  <div>
                    <strong>Fshare verification failed</strong>
                    <p>{validationError}</p>
                  </div>
                </div>
              {/if}
            </div>

            <div class="action-bar">
              <Button variant="ghost" onclick={() => setupStore.prevStep()} disabled={isLoading}
                ><ArrowLeft size={24} class="shrink-0" aria-hidden="true" />
                Back
              </Button>
              <Button variant="secondary" onclick={handleSkipFshareStep} disabled={isLoading}>
                Skip Fshare
              </Button>
              <Button
                variant="primary"
                loading={isLoading}
                disabled={isLoading}
                onclick={handleFshareNext}
              >
                Continue
                <ArrowRight size={24} class="shrink-0" aria-hidden="true" />
              </Button>
            </div>
          </div>
        {/if}

        {#if currentStep === 2}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <FolderOpen size={24} class="shrink-0" aria-hidden="true" />
              </div>
              <div>
                <h1 tabindex="-1">Download &amp; library roots</h1>
                <p>
                  Set where active transfers write and where finished movies and series are placed.
                </p>
              </div>
            </div>

            <div class="form-stack">
              <div class="field-group">
                <label for="setup-download-root">Download root (required)</label>
                <input
                  id="setup-download-root"
                  type="text"
                  class="cui-field field-input mono-field"
                  class:invalid={!!storageErrors.downloadPath}
                  bind:value={setupStore.data.downloadPath}
                  placeholder="/appData/downloads"
                  spellcheck={false}
                  aria-invalid={!!storageErrors.downloadPath}
                  aria-describedby={storageErrors.downloadPath ? 'error-downloadPath' : undefined}
                  oninput={() => delete storageErrors.downloadPath}
                />
                {#if storageErrors.downloadPath}
                  <span id="error-downloadPath" class="field-error" role="alert"
                    >{storageErrors.downloadPath}</span
                  >
                {:else}
                  <span class="field-hint"
                    >Absolute directory for active HTTP and BitTorrent jobs.</span
                  >
                {/if}
              </div>

              <div class="field-row">
                <div class="field-group">
                  <label for="setup-max-concurrent"> Max concurrent downloads (1-10) </label>
                  <input
                    id="setup-max-concurrent"
                    type="number"
                    min="1"
                    max="10"
                    class="cui-field field-input mono-field"
                    class:invalid={!!storageErrors.maxConcurrent}
                    bind:value={setupStore.data.maxConcurrent}
                    aria-invalid={!!storageErrors.maxConcurrent}
                    aria-describedby={storageErrors.maxConcurrent
                      ? 'error-maxConcurrent'
                      : undefined}
                    oninput={() => delete storageErrors.maxConcurrent}
                  />
                  {#if storageErrors.maxConcurrent}
                    <span id="error-maxConcurrent" class="field-error" role="alert"
                      >{storageErrors.maxConcurrent}</span
                    >
                  {/if}
                </div>

                <div class="field-group">
                  <label for="setup-segments-per-file"> Segments per file (1-16) </label>
                  <input
                    id="setup-segments-per-file"
                    type="number"
                    min="1"
                    max="16"
                    class="cui-field field-input mono-field"
                    class:invalid={!!storageErrors.segmentsPerFile}
                    bind:value={setupStore.data.segmentsPerFile}
                    aria-invalid={!!storageErrors.segmentsPerFile}
                    aria-describedby={storageErrors.segmentsPerFile
                      ? 'error-segmentsPerFile'
                      : undefined}
                    oninput={() => delete storageErrors.segmentsPerFile}
                  />
                  {#if storageErrors.segmentsPerFile}
                    <span id="error-segmentsPerFile" class="field-error" role="alert"
                      >{storageErrors.segmentsPerFile}</span
                    >
                  {/if}
                </div>
              </div>

              <div class="field-row">
                <div class="field-group">
                  <label for="setup-movies-root">Movies library root (optional)</label>
                  <input
                    id="setup-movies-root"
                    type="text"
                    class="cui-field field-input mono-field"
                    class:invalid={!!storageErrors.moviesRoot}
                    bind:value={setupStore.data.moviesRoot}
                    placeholder="/media/movies"
                    spellcheck={false}
                    aria-invalid={!!storageErrors.moviesRoot}
                    aria-describedby={storageErrors.moviesRoot ? 'error-moviesRoot' : undefined}
                    oninput={() => delete storageErrors.moviesRoot}
                  />
                  {#if storageErrors.moviesRoot}
                    <span id="error-moviesRoot" class="field-error" role="alert"
                      >{storageErrors.moviesRoot}</span
                    >
                  {:else}
                    <span class="field-hint">Leave empty to keep movies in the download root.</span>
                  {/if}
                </div>

                <div class="field-group">
                  <label for="setup-series-root">Series library root (optional)</label>
                  <input
                    id="setup-series-root"
                    type="text"
                    class="cui-field field-input mono-field"
                    class:invalid={!!storageErrors.seriesRoot}
                    bind:value={setupStore.data.seriesRoot}
                    placeholder="/media/tv"
                    spellcheck={false}
                    aria-invalid={!!storageErrors.seriesRoot}
                    aria-describedby={storageErrors.seriesRoot ? 'error-seriesRoot' : undefined}
                    oninput={() => delete storageErrors.seriesRoot}
                  />
                  {#if storageErrors.seriesRoot}
                    <span id="error-seriesRoot" class="field-error" role="alert"
                      >{storageErrors.seriesRoot}</span
                    >
                  {:else}
                    <span class="field-hint"
                      >Leave empty to keep episodes in the download root.</span
                    >
                  {/if}
                </div>
              </div>

              <div class="field-group">
                <label for="setup-link-kind">Library placement mode</label>
                <select
                  id="setup-link-kind"
                  class="cui-field field-input"
                  bind:value={setupStore.data.linkKind}
                >
                  {#each linkKindOptions as opt (opt.value)}
                    <option value={opt.value}>{opt.label}</option>
                  {/each}
                </select>
                <span class="field-hint">
                  Active BitTorrent transfers never use destructive Move so seeding stays intact.
                </span>
              </div>
            </div>

            <div class="action-bar">
              <Button variant="ghost" onclick={() => setupStore.prevStep()}
                ><ArrowLeft size={24} class="shrink-0" aria-hidden="true" />
                Back
              </Button>
              <Button variant="primary" onclick={handleStorageNext}>
                Continue
                <ArrowRight size={24} class="shrink-0" aria-hidden="true" />
              </Button>
            </div>
          </div>
        {/if}

        {#if currentStep === 3}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <Puzzle size={24} class="shrink-0" aria-hidden="true" />
              </div>
              <div>
                <h1 tabindex="-1">Optional debrid &amp; metadata providers</h1>
                <p>
                  Enable TorBox cached debrid and TMDB / TheTVDB discovery keys now, or configure
                  them later in Settings.
                </p>
              </div>
            </div>

            <div class="form-stack">
              {#each providers as provider (provider.id)}
                {@const id = provider.id}
                {@const keyId = `setup-${id}-key`}
                {@const enabled = `${id}Enabled` as const}
                {@const apiKey = `${id}ApiKey` as const}
                {@const validated = `${id}Validated` as const}
                <div class="provider-card">
                  <div class="provider-head">
                    <div>
                      <h2>{provider.heading}</h2>
                      <p>{provider.description}</p>
                    </div>
                    <div class="toggle-control">
                      <Switch
                        bind:checked={setupStore.data[enabled]}
                        tone="secondary"
                        size="sm"
                        disabled={isLoading}
                        aria-label={`Enable ${provider.name}`}
                        onchange={() => {
                          if (providerError === id) providerError = null;
                        }}
                      />
                      <span>{setupStore.data[enabled] ? 'On' : 'Off'}</span>
                    </div>
                  </div>
                  {#if setupStore.data[enabled]}
                    <div class="provider-fields">
                      <label for={keyId}>{provider.label}</label>
                      <div class="inline-test-row">
                        <input
                          id={keyId}
                          type="password"
                          autocomplete="off"
                          spellcheck={false}
                          class="cui-field field-input mono-field"
                          bind:value={setupStore.data[apiKey]}
                          disabled={isLoading}
                          aria-invalid={providerError === id}
                          aria-describedby={providerError === id ? `${keyId}-error` : undefined}
                          oninput={() => {
                            if (providerError === id) providerError = null;
                            setupStore[validated] = false;
                          }}
                          placeholder={setupStore[`${id}HasSavedKey`]
                            ? 'Saved on server - leave blank to keep'
                            : provider.placeholder}
                        />
                        <Button
                          variant={setupStore[validated] ? 'primary' : 'secondary'}
                          accent={setupStore[validated] ? 'var(--cui-success)' : undefined}
                          size="sm"
                          onclick={() => verifyProvider(provider)}
                          disabled={isLoading ||
                            (id === 'torbox' && !setupStore.data[apiKey].trim())}
                        >
                          {setupStore[validated] ? 'Connected' : 'Test'}
                        </Button>
                      </div>
                      {#if providerError === id}
                        <span class="field-error" id={`${keyId}-error`} role="alert"
                          >{integrationError}</span
                        >
                      {/if}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>

            <div class="action-bar">
              <Button variant="ghost" onclick={() => setupStore.prevStep()} disabled={isLoading}
                ><ArrowLeft size={24} class="shrink-0" aria-hidden="true" />
                Back
              </Button>
              <Button variant="secondary" onclick={skipProviders} disabled={isLoading}>
                Skip providers
              </Button>
              <Button
                variant="primary"
                loading={isLoading}
                disabled={isLoading}
                onclick={handleProvidersNext}
              >
                Continue
                <ArrowRight size={24} class="shrink-0" aria-hidden="true" />
              </Button>
            </div>
          </div>
        {/if}

        {#if currentStep === 4}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <ArrowRightLeft size={24} class="shrink-0" aria-hidden="true" />
              </div>
              <div>
                <h1 tabindex="-1">Import &amp; existing library scan</h1>
                <p>
                  Optional one-time setup: adopt existing movies &amp; series from disk or import
                  from legacy Sonarr / Radarr. Skip if starting fresh.
                </p>
              </div>
            </div>

            <div class="migration-step-host">
              <MigrationTab />
            </div>

            <div class="action-bar">
              <Button variant="ghost" onclick={() => setupStore.prevStep()} disabled={isLoading}
                ><ArrowLeft size={24} class="shrink-0" aria-hidden="true" />
                Back
              </Button>
              <Button
                variant="secondary"
                onclick={() => setupStore.nextStep()}
                disabled={isLoading}
              >
                Skip Step
              </Button>
              <Button variant="primary" onclick={() => setupStore.nextStep()} disabled={isLoading}>
                Continue to Review
                <ArrowRight size={24} class="shrink-0" aria-hidden="true" />
              </Button>
            </div>
          </div>
        {/if}

        {#if currentStep === 5}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <CircleCheckBig size={24} class="shrink-0" aria-hidden="true" />
              </div>
              <div>
                <h1 tabindex="-1">Review &amp; save configuration</h1>
                <p>
                  Confirm your accounts and folder roots. Completing setup persists all selections
                  immediately.
                </p>
              </div>
            </div>

            <div class="review-stack">
              <div class="review-card">
                <div class="review-card-head">
                  <h2>Fshare VIP</h2>
                  <Badge
                    variant={setupStore.data.fshareEmail.trim() ? 'vip' : 'grey'}
                    size="xs"
                    text={setupStore.data.fshareEmail.trim() ? 'Configured' : 'Skipped'}
                  />
                </div>
                <div class="review-row">
                  <User
                    size="1.15rem"
                    color="var(--cui-primary)"
                    class="shrink-0"
                    aria-hidden="true"
                  />
                  <span class="mono-text">
                    {setupStore.data.fshareEmail.trim()
                      ? setupStore.data.fshareEmail.trim()
                      : 'Not configured (skipped)'}
                  </span>
                </div>
              </div>

              <div class="review-card">
                <div class="review-card-head">
                  <h2>Downloads &amp; library</h2>
                  <Badge variant="primary" size="xs" text={setupStore.data.linkKind} />
                </div>
                <div class="review-row">
                  <Download
                    size="1.15rem"
                    color="var(--cui-primary)"
                    class="shrink-0"
                    aria-hidden="true"
                  />
                  <span class="mono-text">
                    {setupStore.data.downloadPath.trim()} ({setupStore.data.maxConcurrent} concurrent,
                    {setupStore.data.segmentsPerFile} segments/file)
                  </span>
                </div>
                <div class="review-row">
                  <Film
                    size="1.15rem"
                    color="var(--cui-primary)"
                    class="shrink-0"
                    aria-hidden="true"
                  />
                  <span class="mono-text">
                    Movies root: {setupStore.data.moviesRoot.trim() || 'Keep in download root'}
                  </span>
                </div>
                <div class="review-row">
                  <Tv
                    size="1.15rem"
                    color="var(--cui-primary)"
                    class="shrink-0"
                    aria-hidden="true"
                  />
                  <span class="mono-text">
                    Series root: {setupStore.data.seriesRoot.trim() || 'Keep in download root'}
                  </span>
                </div>
                <div class="review-row">
                  <ArrowRightLeft
                    size="1.15rem"
                    color="var(--cui-primary)"
                    class="shrink-0"
                    aria-hidden="true"
                  />
                  <span class="mono-text">Placement mode: {setupStore.data.linkKind}</span>
                </div>
              </div>

              <div class="review-card">
                <div class="review-card-head">
                  <h2>Optional providers</h2>
                </div>
                <div class="review-row">
                  <Puzzle
                    size="1.15rem"
                    color="var(--cui-primary)"
                    class="shrink-0"
                    aria-hidden="true"
                  />
                  <span>
                    {[
                      setupStore.data.torboxEnabled ? 'TorBox' : '',
                      setupStore.data.tmdbEnabled ? 'TMDB' : '',
                      setupStore.data.tvdbEnabled ? 'TheTVDB' : '',
                    ]
                      .filter(Boolean)
                      .join(', ') || 'None enabled'}
                  </span>
                </div>
              </div>

              {#if saveError}
                <div class="alert-banner" role="alert">
                  <CircleAlert
                    size={24}
                    color="var(--cui-danger)"
                    class="shrink-0"
                    aria-hidden="true"
                  />
                  <div>
                    <strong>Could not save configuration</strong>
                    <p>{saveError}</p>
                  </div>
                </div>
              {/if}
            </div>

            <div class="action-bar">
              <Button variant="ghost" onclick={() => setupStore.prevStep()} disabled={isLoading}
                ><ArrowLeft size={24} class="shrink-0" aria-hidden="true" />
                Back
              </Button>
              <Button
                variant="primary"
                loading={isLoading}
                disabled={isLoading}
                onclick={handleComplete}
                ><Rocket size={24} class="shrink-0" aria-hidden="true" />
                Complete setup
              </Button>
            </div>
          </div>
        {/if}
      </div>
    {/key}
  </main>
</div>

<style>
  .setup-viewport {
    position: fixed;
    inset: 0;
    background: radial-gradient(
      ellipse at top,
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
      transparent 50%
    );
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-lg);
    padding: var(--cui-space-xl);
    visibility: hidden;
    opacity: 0;
    transition: opacity var(--cui-duration-base) var(--ux-ease);
  }

  .setup-viewport.visible {
    visibility: visible;
    opacity: 1;
  }

  .setup-topbar {
    width: min(920px, 100%);
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .setup-topbar :global(.progress-tracker) {
    flex: 1;
  }

  .setup-panel {
    width: min(920px, 100%);
    height: min(640px, 75vh);
    min-height: 0;
    overflow: hidden auto;
    overscroll-behavior: contain;
  }

  .u042-pane {
    position: relative;
    z-index: var(--cui-z-base);
    min-height: 100%;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    animation: u042-in var(--cui-duration-slow) var(--ux-ease) backwards;
  }

  @keyframes u042-in {
    from {
      opacity: 0;
      transform: translateX(calc(var(--d, 1) * 20px));
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  .pane-body {
    padding: var(--cui-space-xl);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
  }

  .pane-header {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-md);
    padding-bottom: var(--cui-space-md);
    border-bottom: 1px solid var(--cui-line);
  }

  .header-icon {
    width: 52px;
    height: 52px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    color: var(--cui-primary);
  }

  .pane-header h1 {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-2xl);
    color: var(--cui-text-primary);
    margin: 0 0 var(--cui-space-xxs);
  }

  .pane-header p {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    line-height: 1.5;
    margin: 0;
  }

  .setup-outline {
    display: grid;
    gap: var(--cui-space-lg);
    margin: auto 0;
    list-style: none;
  }

  .setup-outline li {
    display: grid;
    grid-template-columns: 52px minmax(0, 1fr);
    gap: var(--cui-space-md);
  }

  .setup-outline :global(svg) {
    justify-self: center;
    color: var(--cui-primary);
  }

  .setup-outline h2 {
    font-size: var(--cui-text-lg);
    line-height: 1.25;
    margin: 0 0 var(--cui-space-xxs);
  }

  .setup-outline p {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    line-height: 1.5;
  }

  .form-stack,
  .review-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    flex: 1;
  }

  .field-row {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-md);
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .field-group label,
  .provider-fields label {
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }

  .field-input {
    font-family: var(--cui-font-body);
  }

  .field-input.mono-field {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .field-input.invalid {
    border-color: var(--cui-danger);
  }

  .field-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .field-error {
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }

  .provider-card,
  .review-card {
    padding-block: var(--cui-space-xs);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .provider-card + .provider-card,
  .review-card + .review-card {
    padding-top: var(--cui-space-lg);
    border-top: 1px solid var(--cui-line);
  }

  .provider-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .provider-head h2,
  .review-card h2 {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
    margin: 0;
  }

  .provider-head p {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    margin: var(--cui-space-xxs) 0 0;
  }

  .toggle-control {
    position: relative;
    min-height: var(--cui-control-height);
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex: none;
    width: 6rem;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
    user-select: none;
  }

  .toggle-control:has(:disabled) {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .provider-fields {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-line);
  }

  .inline-test-row input,
  .field-group {
    min-width: 0;
  }

  .inline-test-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .review-card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .mono-text {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }

  .review-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }

  .alert-banner {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, transparent);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-primary);
  }

  .alert-banner strong {
    display: block;
    color: var(--cui-danger);
    font-size: var(--cui-text-sm);
    margin-bottom: var(--cui-space-xxs);
  }

  .alert-banner p {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .setup-panel.wide {
    width: min(1180px, 100%);
  }

  .migration-step-host {
    flex: 1;
    min-width: 0;
  }

  .action-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--cui-space-sm);
    padding-top: var(--cui-space-md);
    border-top: 1px solid var(--cui-line);
    margin-top: auto;
  }

  @media (min-width: 769px) and (max-height: 820px) {
    .setup-viewport {
      gap: var(--cui-space-md);
      padding-block: var(--cui-space-md);
    }

    .setup-panel {
      height: min(640px, 100%);
    }

    .pane-body {
      padding-block: var(--cui-space-lg);
      gap: var(--cui-space-md);
    }

    .form-stack {
      gap: var(--cui-space-sm);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u042-pane {
      animation: none;
    }
  }

  @media (max-width: 767px) {
    .setup-viewport {
      padding: var(--cui-space-md);
    }

    .setup-topbar {
      flex-direction: column;
      align-items: stretch;
    }

    .pane-body {
      padding: var(--cui-space-md);
    }

    .field-row {
      grid-template-columns: 1fr;
    }

    .action-bar {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
