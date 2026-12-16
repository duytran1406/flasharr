<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { ui } from '$lib/stores/ui.svelte';
  import { setupStore, type LibraryLinkKind } from '$lib/stores/setup.svelte';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { systemStore } from '$lib/stores/system';
  import { accountStore } from '$lib/stores/account.svelte';
  import { settingsStore } from '$lib/stores/settings';
  import SetupProgressTracker, {
    type SetupStep,
  } from '$lib/components/setup/SetupProgressTracker.svelte';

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
  let integrationError = $state('');

  let direction = $state(1);
  let lastStep = 0;
  $effect(() => {
    if (currentStep !== lastStep) {
      direction = currentStep > lastStep ? 1 : -1;
      lastStep = currentStep;
    }
  });

  const steps: SetupStep[] = [
    { id: 0, title: 'Welcome', label: 'INIT' },
    { id: 1, title: 'Fshare VIP', label: 'AUTH' },
    { id: 2, title: 'Storage', label: 'PATHS' },
    { id: 3, title: 'Providers', label: 'EXTEND' },
    { id: 4, title: 'Review', label: 'DEPLOY' },
  ];

  const linkKindOptions: Array<{ value: LibraryLinkKind; label: string }> = [
    { value: 'hardlink', label: 'Hardlink (instant, zero extra disk)' },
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
    const reconfigure =
      $page.url.searchParams.get('reconfigure') === '1' ||
      $page.url.searchParams.get('reconfigure') === 'true';
    if (await setupStore.checkStatus({ reconfigure })) {
      await goto(resolve('/'));
      return;
    }
    await setupStore.loadCurrentConfig();
    ready = true;
    if (ui.showIntro) {
      setTimeout(() => {
        ui.finishIntro();
      }, 1800);
    }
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

  async function handleFshareNext() {
    emailError = '';
    passwordError = '';
    validationError = '';

    const email = setupStore.data.fshareEmail.trim();
    if (!email) {
      emailError = 'Enter your Fshare email address, or choose Skip Fshare.';
      return;
    }
    if (!isValidEmail(email)) {
      emailError = 'Enter a valid email address (for example vip@example.com).';
      return;
    }
    if (!setupStore.data.fsharePassword && !setupStore.fshareHasSavedPassword) {
      passwordError = 'Enter your Fshare password to verify credentials.';
      return;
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
    if (Object.keys(storageErrors).length > 0) return;
    setupStore.nextStep();
  }

  async function handleProvidersNext() {
    integrationError = '';

    if (setupStore.data.torboxEnabled) {
      const hasKey = setupStore.data.torboxApiKey.trim().length > 0 || setupStore.torboxHasSavedKey;
      if (!hasKey) {
        integrationError = 'Enter a TorBox API key or disable TorBox before continuing.';
        return;
      }
      if (setupStore.data.torboxApiKey.trim() && !setupStore.torboxValidated) {
        if (!(await setupStore.testTorbox())) {
          integrationError =
            setupStore.lastError || 'TorBox verification failed. Check the API key.';
          return;
        }
      }
    }

    if (
      setupStore.data.tmdbEnabled &&
      setupStore.data.tmdbApiKey.trim() &&
      !setupStore.tmdbValidated
    ) {
      if (!(await setupStore.testTmdb())) {
        integrationError = setupStore.lastError || 'TMDB verification failed. Check the API key.';
        return;
      }
    }

    if (
      setupStore.data.tvdbEnabled &&
      setupStore.data.tvdbApiKey.trim() &&
      !setupStore.tvdbValidated
    ) {
      if (!(await setupStore.testTvdb())) {
        integrationError =
          setupStore.lastError || 'TheTVDB verification failed. Check the API key.';
        return;
      }
    }

    setupStore.nextStep();
  }

  async function handleComplete() {
    if (await setupStore.completeSetup()) {
      ui.finishIntro();
      activateAppStores();
      await goto(resolve('/'));
    }
  }
</script>

<svelte:head>
  <title>Setup Wizard – Flasharr</title>
</svelte:head>

<div class="setup-viewport" class:visible={!ui.showIntro && ready}>
  <div class="setup-topbar">
    <SetupProgressTracker {steps} {currentStep} onStepClick={(step) => setupStore.goToStep(step)} />
    <button type="button" class="btn-skip-top" onclick={handleSkipSetup} disabled={isLoading}>
      {isReconfigure ? 'RETURN TO APP' : 'SKIP FOR NOW'}
    </button>
  </div>

  <div class="setup-panel" aria-live="polite">
    {#key currentStep}
      <div class="u042-pane" style="--d: {direction}">
        {#if currentStep === 0}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <span class="material-icons" aria-hidden="true">bolt</span>
              </div>
              <div>
                <h1>Configure Flasharr</h1>
                <p>
                  Connect your Fshare VIP or TorBox accounts, set download and library roots, and
                  enable metadata discovery.
                </p>
              </div>
            </div>

            <div class="features-grid">
              <div class="feature-card">
                <span class="material-icons feature-glyph" aria-hidden="true">speed</span>
                <h2>Multi-Segment &amp; BitTorrent</h2>
                <p>Range-accelerated HTTP transfers up to 16 segments plus native BitTorrent.</p>
              </div>
              <div class="feature-card">
                <span class="material-icons feature-glyph" aria-hidden="true">folder_copy</span>
                <h2>Automated Placement</h2>
                <p>Hardlink, move, or copy completed movies and series into clean library roots.</p>
              </div>
              <div class="feature-card">
                <span class="material-icons feature-glyph" aria-hidden="true">travel_explore</span>
                <h2>Metadata &amp; Debrid</h2>
                <p>Optional TorBox cached debrid and TMDB / TheTVDB discovery integration.</p>
              </div>
            </div>

            <div class="action-bar">
              <button
                type="button"
                class="btn-secondary"
                onclick={handleSkipSetup}
                disabled={isLoading}
              >
                SKIP FOR NOW
              </button>
              <button type="button" class="btn-primary" onclick={() => setupStore.nextStep()}>
                BEGIN SETUP
                <span class="material-icons" aria-hidden="true">arrow_forward</span>
              </button>
            </div>
          </div>
        {/if}

        {#if currentStep === 1}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <span class="material-icons" aria-hidden="true">verified_user</span>
              </div>
              <div>
                <h1>Fshare VIP Account</h1>
                <p>
                  Authenticate your Fshare.vn account for direct VIP high-speed link resolution, or
                  skip if using TorBox / BitTorrent only.
                </p>
              </div>
            </div>

            <div class="form-stack">
              <div class="field-group">
                <label for="setup-fshare-email">EMAIL ADDRESS</label>
                <input
                  id="setup-fshare-email"
                  name="email"
                  type="email"
                  autocomplete="email"
                  class="field-input"
                  class:invalid={!!emailError}
                  bind:value={setupStore.data.fshareEmail}
                  oninput={() => {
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
                <label for="setup-fshare-password">PASSWORD</label>
                <input
                  id="setup-fshare-password"
                  name="password"
                  type="password"
                  autocomplete="current-password"
                  class="field-input"
                  class:invalid={!!passwordError}
                  bind:value={setupStore.data.fsharePassword}
                  oninput={() => {
                    setupStore.fshareValidated = false;
                  }}
                  placeholder={setupStore.fshareHasSavedPassword
                    ? 'Saved on server — leave blank to keep current password'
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
                  <span class="material-icons" aria-hidden="true">error_outline</span>
                  <div>
                    <strong>Fshare verification failed</strong>
                    <p>{validationError}</p>
                  </div>
                </div>
              {/if}
            </div>

            <div class="action-bar">
              <button
                type="button"
                class="btn-secondary"
                onclick={() => setupStore.prevStep()}
                disabled={isLoading}
              >
                <span class="material-icons" aria-hidden="true">arrow_back</span>
                BACK
              </button>
              <button
                type="button"
                class="btn-secondary"
                onclick={handleSkipFshareStep}
                disabled={isLoading}
              >
                SKIP FSHARE
              </button>
              <button
                type="button"
                class="btn-primary"
                onclick={handleFshareNext}
                disabled={isLoading}
              >
                {isLoading ? 'VALIDATING...' : 'CONTINUE'}
                <span class="material-icons" aria-hidden="true">arrow_forward</span>
              </button>
            </div>
          </div>
        {/if}

        {#if currentStep === 2}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <span class="material-icons" aria-hidden="true">folder_open</span>
              </div>
              <div>
                <h1>Download &amp; Library Roots</h1>
                <p>
                  Set where active transfers write and where finished movies and series are placed.
                </p>
              </div>
            </div>

            <div class="form-stack">
              <div class="field-group">
                <label for="setup-download-root">DOWNLOAD ROOT (REQUIRED)</label>
                <input
                  id="setup-download-root"
                  type="text"
                  class="field-input"
                  class:invalid={!!storageErrors.downloadPath}
                  bind:value={setupStore.data.downloadPath}
                  placeholder="/appData/downloads"
                  aria-invalid={!!storageErrors.downloadPath}
                />
                {#if storageErrors.downloadPath}
                  <span class="field-error" role="alert">{storageErrors.downloadPath}</span>
                {:else}
                  <span class="field-hint"
                    >Absolute directory for active HTTP and BitTorrent jobs.</span
                  >
                {/if}
              </div>

              <div class="field-row">
                <div class="field-group">
                  <label for="setup-max-concurrent"> MAX CONCURRENT DOWNLOADS (1–10) </label>
                  <input
                    id="setup-max-concurrent"
                    type="number"
                    min="1"
                    max="10"
                    class="field-input"
                    class:invalid={!!storageErrors.maxConcurrent}
                    bind:value={setupStore.data.maxConcurrent}
                    aria-invalid={!!storageErrors.maxConcurrent}
                  />
                  {#if storageErrors.maxConcurrent}
                    <span class="field-error" role="alert">{storageErrors.maxConcurrent}</span>
                  {/if}
                </div>

                <div class="field-group">
                  <label for="setup-segments-per-file"> SEGMENTS PER FILE (1–16) </label>
                  <input
                    id="setup-segments-per-file"
                    type="number"
                    min="1"
                    max="16"
                    class="field-input"
                    class:invalid={!!storageErrors.segmentsPerFile}
                    bind:value={setupStore.data.segmentsPerFile}
                    aria-invalid={!!storageErrors.segmentsPerFile}
                  />
                  {#if storageErrors.segmentsPerFile}
                    <span class="field-error" role="alert">{storageErrors.segmentsPerFile}</span>
                  {/if}
                </div>
              </div>

              <div class="field-row">
                <div class="field-group">
                  <label for="setup-movies-root">MOVIES LIBRARY ROOT (OPTIONAL)</label>
                  <input
                    id="setup-movies-root"
                    type="text"
                    class="field-input"
                    class:invalid={!!storageErrors.moviesRoot}
                    bind:value={setupStore.data.moviesRoot}
                    placeholder="/media/movies"
                    aria-invalid={!!storageErrors.moviesRoot}
                  />
                  {#if storageErrors.moviesRoot}
                    <span class="field-error" role="alert">{storageErrors.moviesRoot}</span>
                  {:else}
                    <span class="field-hint">Leave empty to keep movies in the download root.</span>
                  {/if}
                </div>

                <div class="field-group">
                  <label for="setup-series-root">SERIES LIBRARY ROOT (OPTIONAL)</label>
                  <input
                    id="setup-series-root"
                    type="text"
                    class="field-input"
                    class:invalid={!!storageErrors.seriesRoot}
                    bind:value={setupStore.data.seriesRoot}
                    placeholder="/media/tv"
                    aria-invalid={!!storageErrors.seriesRoot}
                  />
                  {#if storageErrors.seriesRoot}
                    <span class="field-error" role="alert">{storageErrors.seriesRoot}</span>
                  {:else}
                    <span class="field-hint"
                      >Leave empty to keep episodes in the download root.</span
                    >
                  {/if}
                </div>
              </div>

              <div class="field-group">
                <label for="setup-link-kind">LIBRARY PLACEMENT MODE</label>
                <select
                  id="setup-link-kind"
                  class="field-input"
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
              <button type="button" class="btn-secondary" onclick={() => setupStore.prevStep()}>
                <span class="material-icons" aria-hidden="true">arrow_back</span>
                BACK
              </button>
              <button type="button" class="btn-primary" onclick={handleStorageNext}>
                CONTINUE
                <span class="material-icons" aria-hidden="true">arrow_forward</span>
              </button>
            </div>
          </div>
        {/if}

        {#if currentStep === 3}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <span class="material-icons" aria-hidden="true">extension</span>
              </div>
              <div>
                <h1>Optional Debrid &amp; Metadata Providers</h1>
                <p>
                  Enable TorBox cached debrid and TMDB / TheTVDB discovery keys now, or configure
                  them later in Settings.
                </p>
              </div>
            </div>

            <div class="form-stack">
              <div class="provider-card">
                <div class="provider-head">
                  <div>
                    <h2>TorBox Debrid</h2>
                    <p>Cached torrent debrid fallback and high-speed HTTP link resolution.</p>
                  </div>
                  <label class="toggle-control">
                    <input
                      type="checkbox"
                      bind:checked={setupStore.data.torboxEnabled}
                      aria-label="Enable TorBox"
                    />
                    <span>{setupStore.data.torboxEnabled ? 'ENABLED' : 'OFF'}</span>
                  </label>
                </div>
                {#if setupStore.data.torboxEnabled}
                  <div class="provider-fields">
                    <label for="setup-torbox-key">TORBOX API KEY</label>
                    <div class="inline-test-row">
                      <input
                        id="setup-torbox-key"
                        type="password"
                        autocomplete="off"
                        spellcheck={false}
                        class="field-input"
                        bind:value={setupStore.data.torboxApiKey}
                        oninput={() => {
                          setupStore.torboxValidated = false;
                        }}
                        placeholder={setupStore.torboxHasSavedKey
                          ? 'Saved on server — leave blank to keep'
                          : 'Enter TorBox API key'}
                      />
                      <button
                        type="button"
                        class="btn-test"
                        onclick={() => setupStore.testTorbox()}
                        disabled={isLoading || !setupStore.data.torboxApiKey.trim()}
                      >
                        {setupStore.torboxValidated ? 'CONNECTED' : 'TEST'}
                      </button>
                    </div>
                  </div>
                {/if}
              </div>

              <div class="provider-card">
                <div class="provider-head">
                  <div>
                    <h2>TMDB Metadata</h2>
                    <p>Movie &amp; TV trending discovery, posters, and release calendars.</p>
                  </div>
                  <label class="toggle-control">
                    <input
                      type="checkbox"
                      bind:checked={setupStore.data.tmdbEnabled}
                      aria-label="Enable TMDB"
                    />
                    <span>{setupStore.data.tmdbEnabled ? 'ENABLED' : 'OFF'}</span>
                  </label>
                </div>
                {#if setupStore.data.tmdbEnabled}
                  <div class="provider-fields">
                    <label for="setup-tmdb-key"
                      >TMDB V3 API KEY (OPTIONAL IF TMDB_API_KEY SET)</label
                    >
                    <div class="inline-test-row">
                      <input
                        id="setup-tmdb-key"
                        type="password"
                        autocomplete="off"
                        spellcheck={false}
                        class="field-input"
                        bind:value={setupStore.data.tmdbApiKey}
                        oninput={() => {
                          setupStore.tmdbValidated = false;
                        }}
                        placeholder={setupStore.tmdbHasSavedKey
                          ? 'Saved on server — leave blank to keep'
                          : 'Leave empty to use TMDB_API_KEY env var'}
                      />
                      <button
                        type="button"
                        class="btn-test"
                        onclick={() => setupStore.testTmdb()}
                        disabled={isLoading}
                      >
                        {setupStore.tmdbValidated ? 'CONNECTED' : 'TEST'}
                      </button>
                    </div>
                  </div>
                {/if}
              </div>

              <div class="provider-card">
                <div class="provider-head">
                  <div>
                    <h2>TheTVDB Metadata</h2>
                    <p>Series &amp; anime episode numbering and season metadata.</p>
                  </div>
                  <label class="toggle-control">
                    <input
                      type="checkbox"
                      bind:checked={setupStore.data.tvdbEnabled}
                      aria-label="Enable TheTVDB"
                    />
                    <span>{setupStore.data.tvdbEnabled ? 'ENABLED' : 'OFF'}</span>
                  </label>
                </div>
                {#if setupStore.data.tvdbEnabled}
                  <div class="provider-fields">
                    <label for="setup-tvdb-key"
                      >TVDB V4 API KEY (OPTIONAL IF TVDB_API_KEY SET)</label
                    >
                    <div class="inline-test-row">
                      <input
                        id="setup-tvdb-key"
                        type="password"
                        autocomplete="off"
                        spellcheck={false}
                        class="field-input"
                        bind:value={setupStore.data.tvdbApiKey}
                        oninput={() => {
                          setupStore.tvdbValidated = false;
                        }}
                        placeholder={setupStore.tvdbHasSavedKey
                          ? 'Saved on server — leave blank to keep'
                          : 'Leave empty to use TVDB_API_KEY env var'}
                      />
                      <button
                        type="button"
                        class="btn-test"
                        onclick={() => setupStore.testTvdb()}
                        disabled={isLoading}
                      >
                        {setupStore.tvdbValidated ? 'CONNECTED' : 'TEST'}
                      </button>
                    </div>
                  </div>
                {/if}
              </div>

              {#if integrationError}
                <div class="alert-banner" role="alert">
                  <span class="material-icons" aria-hidden="true">error_outline</span>
                  <div>
                    <strong>Provider check failed</strong>
                    <p>{integrationError}</p>
                  </div>
                </div>
              {/if}
            </div>

            <div class="action-bar">
              <button
                type="button"
                class="btn-secondary"
                onclick={() => setupStore.prevStep()}
                disabled={isLoading}
              >
                <span class="material-icons" aria-hidden="true">arrow_back</span>
                BACK
              </button>
              <button
                type="button"
                class="btn-secondary"
                onclick={() => setupStore.nextStep()}
                disabled={isLoading}
              >
                SKIP PROVIDERS
              </button>
              <button
                type="button"
                class="btn-primary"
                onclick={handleProvidersNext}
                disabled={isLoading}
              >
                {isLoading ? 'CHECKING...' : 'CONTINUE'}
                <span class="material-icons" aria-hidden="true">arrow_forward</span>
              </button>
            </div>
          </div>
        {/if}

        {#if currentStep === 4}
          <div class="pane-body">
            <div class="pane-header">
              <div class="header-icon">
                <span class="material-icons" aria-hidden="true">task_alt</span>
              </div>
              <div>
                <h1>Review &amp; Save Configuration</h1>
                <p>
                  Confirm your accounts and folder roots. Completing setup persists all selections
                  immediately.
                </p>
              </div>
            </div>

            <div class="review-stack">
              <div class="review-card">
                <h2>FSHARE VIP</h2>
                <div class="review-row">
                  <span class="material-icons" aria-hidden="true">person</span>
                  <span>
                    {setupStore.data.fshareEmail.trim()
                      ? setupStore.data.fshareEmail.trim()
                      : 'Not configured (skipped)'}
                  </span>
                </div>
              </div>

              <div class="review-card">
                <h2>DOWNLOADS &amp; LIBRARY</h2>
                <div class="review-row">
                  <span class="material-icons" aria-hidden="true">download</span>
                  <span>
                    {setupStore.data.downloadPath.trim()} ({setupStore.data.maxConcurrent} concurrent,
                    {setupStore.data.segmentsPerFile} segments/file)
                  </span>
                </div>
                <div class="review-row">
                  <span class="material-icons" aria-hidden="true">movie</span>
                  <span>
                    Movies root: {setupStore.data.moviesRoot.trim() || 'Keep in download root'}
                  </span>
                </div>
                <div class="review-row">
                  <span class="material-icons" aria-hidden="true">tv</span>
                  <span>
                    Series root: {setupStore.data.seriesRoot.trim() || 'Keep in download root'}
                  </span>
                </div>
                <div class="review-row">
                  <span class="material-icons" aria-hidden="true">swap_horiz</span>
                  <span>Placement mode: {setupStore.data.linkKind}</span>
                </div>
              </div>

              <div class="review-card">
                <h2>OPTIONAL PROVIDERS</h2>
                <div class="review-row">
                  <span class="material-icons" aria-hidden="true">extension</span>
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

              {#if setupStore.lastError}
                <div class="alert-banner" role="alert">
                  <span class="material-icons" aria-hidden="true">error_outline</span>
                  <div>
                    <strong>Could not save configuration</strong>
                    <p>{setupStore.lastError}</p>
                  </div>
                </div>
              {/if}
            </div>

            <div class="action-bar">
              <button
                type="button"
                class="btn-secondary"
                onclick={() => setupStore.prevStep()}
                disabled={isLoading}
              >
                <span class="material-icons" aria-hidden="true">arrow_back</span>
                BACK
              </button>
              <button
                type="button"
                class="btn-primary"
                onclick={handleComplete}
                disabled={isLoading}
              >
                {isLoading ? 'SAVING...' : 'COMPLETE SETUP'}
                <span class="material-icons" aria-hidden="true">rocket_launch</span>
              </button>
            </div>
          </div>
        {/if}
      </div>
    {/key}
  </div>
</div>

<style>
  .setup-viewport {
    position: fixed;
    inset: 0;
    background: radial-gradient(
      circle at top right,
      var(--cui-surface-3) 0%,
      var(--cui-surface-0) 100%
    );
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-md);
    padding: var(--cui-space-xl);
    opacity: 0;
    transition: opacity var(--cui-duration-glacial) var(--cui-ease-standard);
  }

  .setup-viewport.visible {
    opacity: 1;
  }

  .setup-topbar {
    width: min(920px, 95vw);
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .setup-topbar :global(.progress-tracker) {
    flex: 1;
    margin-bottom: var(--cui-space-sm);
  }

  .btn-skip-top {
    min-height: var(--cui-touch-min);
    padding: var(--cui-space-xs) var(--cui-space-md);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    cursor: pointer;
    white-space: nowrap;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .btn-skip-top:hover:not(:disabled) {
    color: var(--cui-text-primary);
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-hover);
  }

  .setup-panel {
    background: linear-gradient(145deg, var(--cui-glass), var(--cui-glass-heavy));
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    width: min(920px, 95vw);
    min-height: min(640px, 75vh);
    max-height: 78vh;
    overflow-y: auto;
    box-shadow: var(--cui-shadow-glass), var(--cui-glow-primary);
    position: relative;
  }

  .setup-panel::-webkit-scrollbar {
    width: var(--cui-space-xs);
  }

  .setup-panel::-webkit-scrollbar-track {
    background: var(--cui-input-bg);
  }

  .setup-panel::-webkit-scrollbar-thumb {
    background: var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
  }

  .u042-pane {
    min-height: 100%;
    animation: u042-in var(--cui-duration-slow) var(--cui-ease-emphasized) both;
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
    min-height: min(638px, 74vh);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
  }

  .pane-header {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-md);
    padding-bottom: var(--cui-space-md);
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .header-icon {
    width: 52px;
    height: 52px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, transparent);
    border-radius: var(--cui-radius-md);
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

  .features-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--cui-space-md);
    flex: 1;
    align-content: center;
  }

  .feature-card {
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: var(--cui-space-lg);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .feature-glyph {
    font-size: 1.75rem;
    color: var(--cui-primary);
  }

  .feature-card h2 {
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
    margin: 0;
  }

  .feature-card p {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    line-height: 1.5;
    margin: 0;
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
    grid-template-columns: repeat(2, 1fr);
    gap: var(--cui-space-md);
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .field-group label,
  .provider-fields label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
    letter-spacing: 0.08em;
  }

  .field-input {
    width: 100%;
    min-height: var(--cui-touch-min);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .field-input:focus {
    outline: none;
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 20%, transparent);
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
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: var(--cui-space-md);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .provider-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .provider-head h2,
  .review-card h2 {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    letter-spacing: 0.06em;
    margin: 0;
  }

  .provider-head p {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    margin: var(--cui-space-xxs) 0 0;
  }

  .toggle-control {
    min-height: var(--cui-touch-min);
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 0 var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
  }

  .provider-fields {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-glass-border);
  }

  .inline-test-row {
    display: flex;
    gap: var(--cui-space-xs);
  }

  .btn-test {
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 40%, transparent);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    cursor: pointer;
  }

  .btn-test:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .review-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }

  .review-row .material-icons {
    font-size: 1.15rem;
    color: var(--cui-primary);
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

  .alert-banner .material-icons {
    color: var(--cui-danger);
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

  .action-bar {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--cui-space-sm);
    padding-top: var(--cui-space-md);
    border-top: 1px solid var(--cui-glass-border);
    margin-top: auto;
  }

  .btn-primary,
  .btn-secondary {
    min-height: var(--cui-touch-min);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-lg);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.08em;
    border-radius: var(--cui-radius-sm);
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .btn-primary {
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    color: var(--cui-primary);
    border: 1px solid var(--cui-primary);
    box-shadow: var(--cui-glow-primary);
  }

  .btn-primary:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-secondary) 18%, transparent);
    border-color: var(--cui-secondary);
    color: var(--cui-secondary);
  }

  .btn-secondary {
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    border: 1px solid var(--cui-glass-border);
  }

  .btn-secondary:hover:not(:disabled) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .btn-primary:disabled,
  .btn-secondary:disabled,
  .btn-skip-top:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  @media (prefers-reduced-motion: reduce) {
    .u042-pane {
      animation: none;
    }
  }

  @media (max-width: 768px) {
    .setup-viewport {
      padding: var(--cui-space-md);
    }

    .setup-topbar {
      flex-direction: column;
      align-items: stretch;
    }

    .setup-panel {
      width: 100%;
      min-height: 0;
      max-height: 82vh;
    }

    .pane-body {
      padding: var(--cui-space-md);
    }

    .features-grid,
    .field-row {
      grid-template-columns: 1fr;
    }

    .action-bar {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
