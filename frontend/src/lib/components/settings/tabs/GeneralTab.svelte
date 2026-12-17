<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { get } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { AuthConfigResponse } from '$lib/api/generated/AuthConfigResponse';
  import type { AuthModeDto } from '$lib/api/generated/AuthModeDto';
  import {
    systemStore,
    isRealtimeConnected,
    realtimeConnectionIndicator,
    type MetadataProvider,
    type StorageStatus,
    type SystemHealth,
  } from '$lib/stores/system';
  import { authStore } from '$lib/stores/auth.svelte';
  import { formatDiskSize } from '$lib/stores/arr';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';

  const METADATA_PROVIDERS = [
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

  const AUTH_MODE_META: Record<
    AuthModeDto,
    { label: string; badgeVariant: 'primary' | 'success' | 'info'; summary: string }
  > = {
    builtin: {
      label: 'Built-in Session & API Key',
      badgeVariant: 'info',
      summary: 'Local encrypted session cookies and header API keys; proxy headers ignored.',
    },
    trusted_proxy: {
      label: 'Trusted Reverse-Proxy SSO',
      badgeVariant: 'primary',
      summary: 'Authelia / Authentik reverse-proxy identity header verified against trusted CIDRs.',
    },
    hybrid: {
      label: 'Hybrid (Proxy SSO + Built-in)',
      badgeVariant: 'success',
      summary:
        'Accepts CIDR-verified reverse-proxy SSO headers alongside local cookies and header API keys.',
    },
  };

  interface Props {
    metadataProviders: MetadataProvider[];
    storageStatus: StorageStatus | null;
    systemHealth: SystemHealth | null;
    initialAuthConfig?: AuthConfigResponse | null;
    initialApiKeySet?: boolean | null;
    onRefresh?: () => Promise<void> | void;
  }

  let {
    metadataProviders,
    storageStatus,
    systemHealth,
    initialAuthConfig = null,
    initialApiKeySet = null,
    onRefresh,
  }: Props = $props();

  // ── M10 Authentication & Trusted Reverse-Proxy / Authelia SSO state ──
  let authConfig = $state<AuthConfigResponse | null>(untrack(() => initialAuthConfig));
  let apiKeySet = $state<boolean | null>(untrack(() => initialApiKeySet));
  let loadingAuth = $state(false);
  let authLoadError = $state('');

  $effect(() => {
    if (initialAuthConfig !== null && initialAuthConfig !== undefined) {
      authConfig = initialAuthConfig;
    }
  });

  $effect(() => {
    if (initialApiKeySet !== null && initialApiKeySet !== undefined) {
      apiKeySet = initialApiKeySet;
    }
  });

  const activeModeMeta = $derived(
    authConfig ? AUTH_MODE_META[authConfig.auth_mode] : AUTH_MODE_META.builtin,
  );

  const proxyFailClosed = $derived(
    authConfig !== null &&
      authConfig.auth_mode !== 'builtin' &&
      (!authConfig.trusted_proxy_enabled || authConfig.trusted_proxies.length === 0),
  );

  const localPasswordAllowed = $derived(authConfig === null || authConfig.local_auth_enabled);

  async function loadAuthPosture() {
    loadingAuth = true;
    authLoadError = '';
    try {
      const [cfgResult, keyResult] = await Promise.allSettled([
        get<AuthConfigResponse>('/api/auth/config'),
        authStore.apiKeyIsSet(),
      ]);

      if (cfgResult.status === 'fulfilled') {
        authConfig = cfgResult.value;
      } else {
        const reason = cfgResult.reason;
        authLoadError =
          reason instanceof ApiError
            ? reason.message
            : 'Could not read authentication posture from /api/auth/config.';
      }

      if (keyResult.status === 'fulfilled') {
        apiKeySet = keyResult.value;
      }
    } finally {
      loadingAuth = false;
    }
  }

  onMount(() => {
    if (authConfig === null || apiKeySet === null) {
      void loadAuthPosture();
    }
  });

  // ── Admin API key rotation modal ──
  let apiKeyModalOpen = $state(false);
  let rotatingApiKey = $state(false);
  let rotatedApiKey = $state('');
  let revealRotatedKey = $state(false);
  let copiedRotatedKey = $state(false);
  let apiKeyError = $state('');

  function openApiKeyModal() {
    apiKeyModalOpen = true;
    rotatedApiKey = '';
    revealRotatedKey = false;
    copiedRotatedKey = false;
    apiKeyError = '';
  }

  function closeApiKeyModal() {
    if (rotatingApiKey) return;
    apiKeyModalOpen = false;
    rotatedApiKey = '';
    revealRotatedKey = false;
    copiedRotatedKey = false;
    apiKeyError = '';
  }

  async function handleRotateApiKey() {
    rotatingApiKey = true;
    apiKeyError = '';
    copiedRotatedKey = false;
    try {
      const freshKey = await authStore.rotateApiKey();
      rotatedApiKey = freshKey;
      apiKeySet = true;
      toasts.success('Admin API key rotated. Copy the new key before closing.');
    } catch (error) {
      apiKeyError =
        error instanceof Error
          ? error.message
          : 'Could not rotate the admin API key. Check your session and try again.';
    } finally {
      rotatingApiKey = false;
    }
  }

  async function copyRotatedApiKey() {
    if (!rotatedApiKey) return;
    const ok = await copyToClipboard(rotatedApiKey);
    copiedRotatedKey = ok;
    if (ok) toasts.success('Admin API key copied to clipboard.');
    else toasts.error('Clipboard access unavailable. Select and copy the key manually.');
  }

  // ── Metadata provider editing ──
  let editingProvider = $state<string | null>(null);
  let providerKeyInput = $state('');
  let showProviderKey = $state(false);
  let providerFeedback = $state('');
  let providerError = $state('');
  let testingProvider = $state(false);
  let savingProvider = $state(false);

  function providerRow(provider: string): MetadataProvider {
    return (
      metadataProviders.find((row) => row.provider === provider) ?? {
        provider,
        configured: false,
        source: 'none',
        maskedKey: '',
        reachable: null,
        message: '',
      }
    );
  }

  function openProviderEditor(provider: string) {
    editingProvider = provider;
    providerKeyInput = '';
    showProviderKey = false;
    providerFeedback = '';
    providerError = '';
  }

  function closeProviderEditor() {
    if (savingProvider || testingProvider) return;
    editingProvider = null;
    providerKeyInput = '';
    showProviderKey = false;
    providerFeedback = '';
    providerError = '';
  }

  async function testProviderKey() {
    if (!editingProvider) return;
    testingProvider = true;
    providerFeedback = providerError = '';
    const result = await systemStore.testMetadataProvider(editingProvider, providerKeyInput);
    testingProvider = false;
    if (result.success) providerFeedback = result.message ?? 'Connection verified.';
    else providerError = result.message ?? 'Connection check failed.';
  }

  async function saveProviderKey() {
    if (!editingProvider) return;
    if (!providerKeyInput.trim()) {
      providerError = 'Enter an API key to save.';
      return;
    }
    savingProvider = true;
    providerFeedback = providerError = '';
    const result = await systemStore.saveMetadataProvider(editingProvider, providerKeyInput);
    savingProvider = false;
    if (!result.success) {
      providerError = result.message ?? 'Could not save metadata provider key.';
      return;
    }
    toasts.success(result.message ?? 'Metadata provider API key saved.');
    closeProviderEditor();
  }

  // ── Session sign-out & Password change ──
  let signingOut = $state(false);
  let passwordModalOpen = $state(false);

  async function handleSignOut() {
    if (signingOut) return;
    signingOut = true;
    try {
      await authStore.logout();
    } finally {
      signingOut = false;
    }
  }
  let currentPassword = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');
  let changingPassword = $state(false);
  let passwordError = $state('');

  function closePasswordModal() {
    if (changingPassword) return;
    passwordModalOpen = false;
    currentPassword = newPassword = confirmPassword = passwordError = '';
  }

  async function changePassword() {
    passwordError = '';
    if (newPassword !== confirmPassword) {
      passwordError = 'New passwords do not match.';
      return;
    }
    changingPassword = true;
    try {
      await authStore.changePassword(currentPassword, newPassword);
      changingPassword = false;
      toasts.success('Password updated. Other active sessions were signed out.');
      closePasswordModal();
    } catch (error) {
      passwordError = error instanceof Error ? error.message : 'Unable to change password.';
    } finally {
      changingPassword = false;
    }
  }
</script>

<div class="general-bento-grid">
  <!-- Card 1 (Full-width): M10 Authentication, Trusted Reverse-Proxy SSO & Admin Credentials -->
  <section class="bento-card bento-general bento-wide" aria-labelledby="general-auth-sso">
    <div class="bento-head cyan-accent auth-card-head">
      <div class="head-title-group">
        <span class="material-icons" aria-hidden="true">verified_user</span>
        <h2 id="general-auth-sso">AUTHENTICATION &amp; TRUSTED REVERSE-PROXY SSO</h2>
      </div>
      <div class="head-actions">
        {#if authConfig}
          <Badge variant={activeModeMeta.badgeVariant} noDot={false}>
            MODE: {authConfig.auth_mode.toUpperCase()}
          </Badge>
        {/if}
        <Button
          size="sm"
          variant="ghost"
          icon="refresh"
          loading={loadingAuth}
          disabled={loadingAuth}
          title="Re-read /api/auth/config and API key status"
          onclick={() => {
            void loadAuthPosture();
          }}
        >
          Verify
        </Button>
      </div>
    </div>

    <div class="auth-hero-strip">
      <div class="auth-halftone" aria-hidden="true"></div>
      <div class="identity-cluster">
        <div class="administrator-avatar" aria-hidden="true">
          <span class="material-icons">
            {authConfig?.authenticated_via_proxy ? 'shield' : 'person'}
          </span>
        </div>
        <div class="administrator-copy">
          <div class="identity-row">
            <b>{authStore.session?.username || 'Administrator'}</b>
            {#if authConfig?.authenticated_via_proxy}
              <Badge variant="primary" noDot={false}>
                SSO · {authConfig.proxy_user_header}
              </Badge>
            {:else if authStore.session?.authenticated}
              <Badge variant="success" noDot={false}>LOCAL SESSION</Badge>
            {:else}
              <Badge variant="warning" noDot={false}>SESSION UNVERIFIED</Badge>
            {/if}
          </div>
          <p class="identity-summary">
            {#if authConfig?.authenticated_via_proxy}
              Authenticated via CIDR-verified reverse-proxy header (<code>
                {authConfig.proxy_user_header}
              </code>).
            {:else}
              {activeModeMeta.summary}
            {/if}
          </p>
        </div>
      </div>

      <div class="security-cta-cluster">
        <Button
          variant="secondary"
          size="sm"
          icon="vpn_key"
          disabled={authConfig !== null && !authConfig.api_key_auth_enabled}
          title={authConfig && !authConfig.api_key_auth_enabled
            ? 'Header API keys are disabled while FLASHARR_AUTH_MODE=trusted_proxy'
            : 'Generate a replacement header API key'}
          onclick={openApiKeyModal}
        >
          Rotate API Key
        </Button>
        <Button
          variant="ghost"
          size="sm"
          icon="password"
          disabled={!localPasswordAllowed}
          title={!localPasswordAllowed
            ? 'Local password sign-in is disabled while FLASHARR_AUTH_MODE=trusted_proxy'
            : 'Change local administrator password'}
          onclick={() => (passwordModalOpen = true)}
        >
          Change Password
        </Button>
        {#if !authConfig?.authenticated_via_proxy}
          <Button
            variant="danger"
            size="sm"
            icon="logout"
            loading={signingOut}
            disabled={signingOut}
            title="End this browser administrator session"
            onclick={() => {
              void handleSignOut();
            }}
          >
            Sign Out
          </Button>
        {/if}
      </div>
    </div>

    <div class="general-card-body auth-body">
      {#if authLoadError}
        <div class="status-alert alert-danger" role="alert">
          <span class="material-icons" aria-hidden="true">error_outline</span>
          <span>{authLoadError}</span>
          <Button size="sm" variant="ghost" onclick={() => void loadAuthPosture()}>Retry</Button>
        </div>
      {/if}

      {#if proxyFailClosed}
        <div class="status-alert alert-warning" role="status">
          <span class="material-icons" aria-hidden="true">gpp_maybe</span>
          <p>
            <strong>Zero-Spoof Fail-Closed Active:</strong>
            <code>FLASHARR_AUTH_MODE={authConfig?.auth_mode}</code> is configured without any
            <code>FLASHARR_TRUSTED_PROXIES</code> CIDRs. Reverse-proxy identity headers are rejected until
            at least one trusted proxy IPv4/IPv6 CIDR is set.
          </p>
        </div>
      {/if}

      <div class="auth-telemetry-grid">
        <div class="telemetry-cell">
          <small>ACTIVE AUTH MODE</small>
          <div class="telemetry-val">
            <code class="mode-pill">{authConfig?.auth_mode ?? 'builtin'}</code>
            <span>{activeModeMeta.label}</span>
          </div>
        </div>

        <div class="telemetry-cell">
          <small>PROXY IDENTITY HEADER</small>
          <div class="telemetry-val">
            <code>{authConfig?.proxy_user_header || 'Remote-User'}</code>
            <span>Authelia / Authentik SSO</span>
          </div>
        </div>

        <div class="telemetry-cell">
          <small>REVERSE-PROXY SSO GATE</small>
          <div class="telemetry-val">
            {#if authConfig?.trusted_proxy_enabled}
              <Badge variant="success" noDot={false}>ENABLED · CIDR VERIFIED</Badge>
            {:else if proxyFailClosed}
              <Badge variant="danger" noDot={false}>FAIL-CLOSED · NO CIDRS</Badge>
            {:else}
              <Badge variant="default" noDot={false}>INACTIVE · BUILTIN</Badge>
            {/if}
          </div>
        </div>

        <div class="telemetry-cell">
          <small>ADMIN HEADER API KEY</small>
          <div class="telemetry-val">
            {#if authConfig && !authConfig.api_key_auth_enabled}
              <Badge variant="warning" noDot={false}>DISABLED IN PROXY MODE</Badge>
            {:else if apiKeySet === true}
              <Badge variant="success" noDot={false}>SET · HASHED</Badge>
            {:else if apiKeySet === false}
              <Badge variant="warning" noDot={false}>NOT CONFIGURED</Badge>
            {:else}
              <Badge variant="default" noDot={false}>CHECKING</Badge>
            {/if}
            <span><code>X-Api-Key</code> / <code>Bearer</code></span>
          </div>
        </div>
      </div>

      <div class="auth-details-split">
        <div class="auth-detail-box">
          <span class="sub-label">ACCEPTED AUTHENTICATION CHANNELS</span>
          <div class="channel-chips">
            <span class="channel-chip" class:enabled={authConfig?.local_auth_enabled ?? true}>
              <span class="material-icons" aria-hidden="true">
                {(authConfig?.local_auth_enabled ?? true) ? 'check_circle' : 'block'}
              </span>
              Local Session Cookie
            </span>
            <span class="channel-chip" class:enabled={authConfig?.trusted_proxy_enabled ?? false}>
              <span class="material-icons" aria-hidden="true">
                {authConfig?.trusted_proxy_enabled ? 'verified' : 'shield'}
              </span>
              Proxy Header ({authConfig?.proxy_user_header || 'Remote-User'})
            </span>
            <span class="channel-chip" class:enabled={authConfig?.api_key_auth_enabled ?? true}>
              <span class="material-icons" aria-hidden="true">
                {(authConfig?.api_key_auth_enabled ?? true) ? 'vpn_key' : 'key_off'}
              </span>
              Header API Key
            </span>
          </div>
        </div>

        <div class="auth-detail-box">
          <span class="sub-label">
            TRUSTED REVERSE-PROXY CIDRS ({authConfig?.trusted_proxies.length ?? 0})
          </span>
          {#if authConfig && authConfig.trusted_proxies.length > 0}
            <div class="cidr-chips">
              {#each authConfig.trusted_proxies as cidr (cidr)}
                <code class="cidr-chip">
                  <span class="material-icons" aria-hidden="true">lan</span>{cidr}
                </code>
              {/each}
            </div>
          {:else}
            <p class="cidr-empty">
              No trusted proxy CIDRs configured (<code>FLASHARR_TRUSTED_PROXIES</code>). Direct TCP
              peer verification rejects unverified forwarded identity headers.
            </p>
          {/if}
        </div>
      </div>
    </div>
  </section>

  <!-- Card 2: Metadata Providers -->
  <section class="bento-card bento-general" aria-labelledby="general-metadata">
    <div class="bento-head cyan-accent">
      <span class="material-icons" aria-hidden="true">hub</span>
      <h2 id="general-metadata">METADATA PROVIDERS</h2>
    </div>
    <div class="general-card-body">
      <div class="provider-grid">
        {#each METADATA_PROVIDERS as provider (provider.id)}
          {@const row = providerRow(provider.id)}
          <article class="provider-tile">
            <a
              class="provider-logo"
              href={provider.url}
              target="_blank"
              rel="noreferrer external"
              aria-label={`Open ${provider.name}`}
            >
              <img src={provider.logo} alt={`${provider.name} logo`} />
            </a>
            <div class="provider-copy">
              <b>{provider.name}</b>
              <span
                class="provider-status"
                class:connected={row.reachable === true}
                class:unavailable={row.reachable === false}
                role="status"
              >
                <span class="provider-status-dot" aria-hidden="true"></span>
                {row.reachable === true
                  ? 'Connected'
                  : row.reachable === false
                    ? 'Unavailable'
                    : row.configured
                      ? 'Configured'
                      : 'Not configured'}
              </span>
            </div>
            <Button
              class="metadata-edit"
              size="sm"
              variant="ghost"
              title={`Edit ${provider.name} metadata provider`}
              onclick={() => openProviderEditor(provider.id)}
            >
              <span class="material-icons" aria-hidden="true">edit</span>
              <span class="sr-only">Edit {provider.name} metadata provider</span>
            </Button>
          </article>
        {/each}
      </div>
      <p class="provider-attribution">
        This product uses the
        <a href="https://www.themoviedb.org" target="_blank" rel="noreferrer external">TMDB API</a>
        but is not endorsed or certified by TMDB. Metadata provided by
        <a href="https://thetvdb.com/subscribe" target="_blank" rel="noreferrer external">
          TheTVDB
        </a>.
      </p>
    </div>
  </section>

  <!-- Card 3: Mounted Storage & Library Roots -->
  <section class="bento-card bento-general" aria-labelledby="general-storage">
    <div class="bento-head cyan-accent">
      <span class="material-icons" aria-hidden="true">storage</span>
      <h2 id="general-storage">MOUNTED STORAGE</h2>
    </div>
    <div class="general-card-body storage-card">
      {#if storageStatus}
        <div class="storage-status">
          <span class="material-icons" aria-hidden="true">
            {storageStatus.mounted ? (storageStatus.read_only ? 'lock' : 'check_circle') : 'error'}
          </span>
          <div>
            <b>{storageStatus.message || 'Library root mounted'}</b>
            <small class="mono">{storageStatus.path || '—'}</small>
          </div>
        </div>
        <div class="storage-metrics">
          <div>
            <small>AVAILABLE</small>
            <b>{formatDiskSize(storageStatus.available_bytes || 0)}</b>
          </div>
          <div>
            <small>TOTAL</small>
            <b>{formatDiskSize(storageStatus.total_bytes || 0)}</b>
          </div>
        </div>
        <div
          class="storage-meter"
          role="progressbar"
          aria-label="Storage used"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={storageStatus.used_percent || 0}
        >
          <span style={`width:${storageStatus.used_percent || 0}%`}></span>
        </div>
        <small class="storage-caption">{storageStatus.used_percent || 0}% capacity used</small>
      {:else}
        <div class="storage-empty">
          <span class="material-icons" aria-hidden="true">folder_open</span>
          <div>
            <b>No library root folders reported yet</b>
            <p>
              Configure Movie and Series root folders in Embedded Automation Settings to track free
              disk capacity and atomic hardlink placement.
            </p>
          </div>
        </div>
        <a class="storage-link" href={resolve('/arr/settings')}>
          <span class="material-icons" aria-hidden="true">tune</span>
          <span>Configure Root Folders &amp; Quality Profiles</span>
        </a>
      {/if}
    </div>
  </section>

  <!-- Card 4 (Full-width compact): Flasharr Runtime & Multiplexed Realtime Telemetry -->
  <section class="bento-card bento-general bento-wide" aria-labelledby="general-runtime">
    <div class="bento-head cyan-accent auth-card-head">
      <div class="head-title-group">
        <span class="material-icons" aria-hidden="true">monitor_heart</span>
        <h2 id="general-runtime">FLASHARR RUNTIME &amp; REALTIME ENGINE</h2>
      </div>
      {#if onRefresh}
        <Button
          size="sm"
          variant="ghost"
          icon="sync"
          onclick={() => {
            void onRefresh();
          }}
        >
          Sync All
        </Button>
      {/if}
    </div>
    <div class="general-card-body runtime-grid">
      <div>
        <small>BACKEND SERVICE</small>
        <b>
          <Badge variant={systemHealth?.status === 'ok' ? 'success' : 'danger'} noDot={false}>
            {systemHealth?.status === 'ok' ? 'Online' : 'Unavailable'}
          </Badge>
        </b>
      </div>
      <div>
        <small>BUILD VERSION</small>
        <b class="mono">{systemHealth?.version || 'Unknown'}</b>
      </div>
      <div>
        <small>MULTIPLEXED SOCKET (<code>/api/ws</code>)</small>
        <b>
          <Badge variant={$isRealtimeConnected ? 'success' : 'warning'} noDot={false}>
            {$realtimeConnectionIndicator.text}
          </Badge>
        </b>
      </div>
      <div>
        <small>SYNC ARCHITECTURE</small>
        <b class="mono">Event-driven · Zero background polling</b>
      </div>
    </div>
  </section>
</div>

<!-- Admin API Key Rotation Modal -->
<Modal
  open={apiKeyModalOpen}
  onClose={closeApiKeyModal}
  maxWidth="520px"
  accent="var(--cui-primary)"
  ariaLabel="Rotate administrator header API key"
>
  {#snippet header()}
    <div class="general-modal-head">
      <div>
        <p class="modal-title">ADMIN HEADER API KEY</p>
        <p class="modal-sub">
          Authenticate external scripts via <code>X-Api-Key</code> or
          <code>Authorization: Bearer</code>.
        </p>
      </div>
      <button
        class="close-btn"
        aria-label="Close"
        disabled={rotatingApiKey}
        onclick={closeApiKeyModal}
      >
        <span class="material-icons">close</span>
      </button>
    </div>
  {/snippet}

  <div class="general-form">
    {#if rotatedApiKey}
      <p class="field-label">NEW API KEY (SHOWN ONCE)</p>
      <div class="general-input key-reveal-box">
        <input
          id="rotated-admin-api-key"
          class="mono-key-input"
          type={revealRotatedKey ? 'text' : 'password'}
          value={rotatedApiKey}
          readonly
          aria-label="Newly rotated admin API key"
        />
        <button
          type="button"
          aria-label={revealRotatedKey ? 'Hide API key' : 'Reveal API key'}
          onclick={() => (revealRotatedKey = !revealRotatedKey)}
        >
          <span class="material-icons">
            {revealRotatedKey ? 'visibility_off' : 'visibility'}
          </span>
        </button>
      </div>
      <p class="key-warning" role="status">
        Copy this key now. Flasharr stores only its cryptographic hash and cannot display it again.
        Query-string <code>?apikey=</code> parameters are rejected by M10 security policy.
      </p>
      <div class="general-form-actions">
        <Button
          variant="secondary"
          size="sm"
          icon={copiedRotatedKey ? 'check' : 'content_copy'}
          onclick={copyRotatedApiKey}
        >
          {copiedRotatedKey ? 'Copied' : 'Copy API Key'}
        </Button>
        <Button variant="primary" size="sm" onclick={closeApiKeyModal}>Done</Button>
      </div>
    {:else}
      <p class="modal-body-copy">
        Current key status:
        <strong>{apiKeySet ? 'Configured (hashed in secret store)' : 'Not configured'}</strong>.
        Rotating generates a fresh cryptographic token and immediately revokes the previous key for
        all header-authenticated clients.
      </p>
      {#if apiKeyError}
        <p class="general-error" role="alert">{apiKeyError}</p>
      {/if}
      <div class="general-form-actions">
        <Button variant="ghost" size="sm" disabled={rotatingApiKey} onclick={closeApiKeyModal}>
          Cancel
        </Button>
        <Button
          variant="primary"
          size="sm"
          icon="autorenew"
          loading={rotatingApiKey}
          disabled={rotatingApiKey}
          onclick={handleRotateApiKey}
        >
          Rotate &amp; Reveal Key
        </Button>
      </div>
    {/if}
  </div>
</Modal>

<!-- Change Password Modal -->
<Modal
  open={passwordModalOpen}
  onClose={closePasswordModal}
  maxWidth="480px"
  accent="var(--cui-primary)"
  ariaLabel="Change administrator password"
>
  {#snippet header()}
    <div class="general-modal-head">
      <div>
        <p class="modal-title">CHANGE PASSWORD</p>
        <p class="modal-sub">Other active browser sessions will be signed out.</p>
      </div>
      <button
        class="close-btn"
        aria-label="Close"
        disabled={changingPassword}
        onclick={closePasswordModal}
      >
        <span class="material-icons">close</span>
      </button>
    </div>
  {/snippet}
  <form
    class="general-form"
    onsubmit={(event) => {
      event.preventDefault();
      void changePassword();
    }}
  >
    <label class="field-label" for="administrator-current-password">CURRENT PASSWORD</label>
    <div class="general-input">
      <input
        id="administrator-current-password"
        name="current-password"
        type="password"
        bind:value={currentPassword}
        autocomplete="current-password"
        required
      />
    </div>
    <label class="field-label" for="administrator-new-password">
      NEW PASSWORD (MIN 12 CHARACTERS)
    </label>
    <div class="general-input">
      <input
        id="administrator-new-password"
        name="new-password"
        type="password"
        bind:value={newPassword}
        autocomplete="new-password"
        minlength="12"
        required
      />
    </div>
    <label class="field-label" for="administrator-confirm-password">CONFIRM NEW PASSWORD</label>
    <div class="general-input">
      <input
        id="administrator-confirm-password"
        name="confirm-password"
        type="password"
        bind:value={confirmPassword}
        autocomplete="new-password"
        minlength="12"
        required
      />
    </div>
    {#if passwordError}
      <p class="general-error" role="alert">{passwordError}</p>
    {/if}
    <div class="general-form-actions">
      <Button variant="ghost" disabled={changingPassword} onclick={closePasswordModal}>
        Cancel
      </Button>
      <Button
        type="submit"
        loading={changingPassword}
        disabled={changingPassword ||
          !currentPassword ||
          newPassword.length < 12 ||
          !confirmPassword}
      >
        Change password
      </Button>
    </div>
  </form>
</Modal>

<!-- Edit Metadata Provider Modal -->
<Modal
  open={!!editingProvider}
  onClose={closeProviderEditor}
  maxWidth="480px"
  accent="var(--cui-gold)"
  ariaLabel="Edit metadata provider API key"
>
  {#snippet header()}
    <div class="general-modal-head">
      <div>
        <p class="modal-title">EDIT {editingProvider?.toUpperCase()} API KEY</p>
        <p class="modal-sub">Test before saving. Saved credentials apply immediately.</p>
      </div>
      <button
        class="close-btn"
        aria-label="Close"
        disabled={savingProvider || testingProvider}
        onclick={closeProviderEditor}
      >
        <span class="material-icons">close</span>
      </button>
    </div>
  {/snippet}
  <form
    class="general-form"
    onsubmit={(event) => {
      event.preventDefault();
      void saveProviderKey();
    }}
  >
    <p class="field-label">
      CURRENT KEY
      <span class="mono">
        {editingProvider ? providerRow(editingProvider).maskedKey || 'Not configured' : ''}
      </span>
    </p>
    <label class="field-label" for="general-provider-key">NEW API KEY</label>
    <div class="general-input">
      <input
        id="general-provider-key"
        type={showProviderKey ? 'text' : 'password'}
        bind:value={providerKeyInput}
        placeholder="Paste a replacement key"
        autocomplete="off"
      />
      <button
        type="button"
        aria-label={showProviderKey ? 'Hide API key' : 'Reveal API key'}
        onclick={() => (showProviderKey = !showProviderKey)}
      >
        <span class="material-icons">{showProviderKey ? 'visibility_off' : 'visibility'}</span>
      </button>
    </div>
    {#if providerError}
      <p class="general-error" role="alert">{providerError}</p>
    {:else if providerFeedback}
      <p class="general-feedback" role="status">{providerFeedback}</p>
    {/if}
    <div class="general-form-actions">
      <Button
        size="sm"
        variant="ghost"
        disabled={savingProvider || testingProvider}
        onclick={closeProviderEditor}
      >
        Cancel
      </Button>
      <Button
        size="sm"
        variant="ghost"
        loading={testingProvider}
        disabled={savingProvider || testingProvider}
        onclick={testProviderKey}
      >
        Test
      </Button>
      <Button
        type="submit"
        size="sm"
        accent="var(--cui-gold)"
        loading={savingProvider}
        disabled={savingProvider || testingProvider || !providerKeyInput.trim()}
      >
        Save
      </Button>
    </div>
  </form>
</Modal>

<style>
  .general-bento-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-md);
    max-width: 1220px;
    width: 100%;
    margin: 0 auto;
    padding-bottom: var(--cui-space-lg);
  }

  .bento-general {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex-direction: column;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    background: var(--cui-glass);
    box-shadow: var(--cui-shadow-glass);
  }

  .bento-wide {
    grid-column: 1 / -1;
  }

  .auth-card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }

  .head-title-group {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .head-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .auth-hero-strip {
    position: relative;
    overflow: hidden;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      120deg,
      color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-2)) 0%,
      var(--cui-surface-1) 70%
    );
  }

  .auth-halftone {
    position: absolute;
    inset: 0;
    pointer-events: none;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 10px 10px;
    opacity: 0.14;
    mask-image: linear-gradient(to left, black 0%, transparent 55%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 55%);
  }

  .identity-cluster {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--cui-space-md);
    min-width: 0;
    flex: 1 1 320px;
  }

  .administrator-avatar {
    display: grid;
    width: 56px;
    height: 56px;
    flex-shrink: 0;
    place-items: center;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-0));
    color: var(--cui-primary);
  }

  .administrator-avatar .material-icons {
    font-size: 1.65rem;
  }

  .administrator-copy {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .identity-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .identity-row b {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
  }

  .identity-summary {
    margin: 0;
    max-width: 65ch;
    color: var(--cui-text-secondary);
    font-size: 0.8rem;
    line-height: 1.45;
  }

  .identity-summary code,
  .status-alert code,
  .telemetry-val code,
  .cidr-empty code,
  .modal-sub code,
  .key-warning code,
  .runtime-grid code {
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
  }

  .security-cta-cluster {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .general-card-body {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
  }

  .auth-body {
    gap: var(--cui-space-md);
  }

  .status-alert {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    font-size: 0.8rem;
    line-height: 1.45;
  }

  .status-alert p {
    margin: 0;
    flex: 1;
  }

  .alert-danger {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
  }

  .alert-warning {
    border-color: color-mix(in srgb, var(--cui-gold) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 9%, var(--cui-surface-1));
    color: var(--cui-text-primary);
  }

  .alert-warning .material-icons {
    color: var(--cui-gold);
    font-size: 1.15rem;
  }

  .auth-telemetry-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .telemetry-cell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 20%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-1));
    min-width: 0;
  }

  .telemetry-cell small,
  .sub-label,
  .storage-metrics small,
  .runtime-grid small {
    display: block;
    color: var(--cui-text-tertiary);
    font: 800 0.62rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.08em;
    font-variant-numeric: tabular-nums;
  }

  .telemetry-val {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.3rem;
    min-width: 0;
  }

  .telemetry-val span {
    color: var(--cui-text-secondary);
    font-size: 0.74rem;
    line-height: 1.35;
  }

  .mode-pill {
    font-weight: 700;
  }

  .auth-details-split {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .auth-detail-box {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 82%, transparent);
    min-width: 0;
  }

  .channel-chips,
  .cidr-chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .channel-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.35rem 0.6rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
    color: var(--cui-text-tertiary);
    font: 700 0.68rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.03em;
  }

  .channel-chip .material-icons {
    font-size: 0.9rem;
  }

  .channel-chip.enabled {
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-0));
    color: var(--cui-text-primary);
  }

  .channel-chip.enabled .material-icons {
    color: var(--cui-secondary);
  }

  .cidr-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.32rem 0.6rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    background: var(--cui-surface-0);
    color: var(--cui-primary);
    font: 700 0.72rem/1.2 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .cidr-chip .material-icons {
    font-size: 0.85rem;
  }

  .cidr-empty {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: 0.75rem;
    line-height: 1.45;
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-size: 0.74rem;
    font-variant-numeric: tabular-nums;
  }

  .provider-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .provider-tile {
    display: grid;
    grid-template-columns: 60px minmax(0, 1fr) 44px;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
    min-height: 96px;
    padding: var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-2));
    box-sizing: border-box;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .provider-tile:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 52%, var(--cui-glass-border));
  }

  .provider-logo {
    display: grid;
    place-items: center;
    width: 60px;
    height: 60px;
    padding: var(--cui-space-xs);
    box-sizing: border-box;
  }

  .provider-logo img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .provider-copy {
    display: flex;
    min-width: 0;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--cui-space-xs);
  }

  .provider-copy b {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-base);
  }

  .provider-status {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    color: var(--cui-gold);
    font: 700 0.68rem/1 var(--cui-font-mono);
  }

  .provider-status.connected {
    color: var(--cui-success);
  }

  .provider-status.unavailable {
    color: var(--cui-danger);
  }

  .provider-status-dot {
    width: 7px;
    height: 7px;
    border-radius: var(--cui-radius-full);
    background: currentColor;
    box-shadow: 0 0 7px currentColor;
  }

  :global(.metadata-edit.flasharr-btn) {
    display: grid;
    width: var(--cui-touch-min);
    min-width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    place-items: center;
    padding: 0;
    border-color: color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
    color: var(--cui-primary);
  }

  :global(.metadata-edit.flasharr-btn .material-icons) {
    font-size: 1rem;
  }

  .provider-attribution {
    margin: auto 0 0;
    color: var(--cui-text-tertiary);
    font-size: 0.68rem;
    line-height: 1.5;
  }

  .provider-attribution a {
    color: var(--cui-primary);
  }

  .storage-status {
    display: flex;
    align-items: center;
    gap: var(--cui-space-md);
    min-width: 0;
  }

  .storage-status > .material-icons {
    font-size: 1.9rem;
    color: var(--cui-primary);
  }

  .storage-status div {
    min-width: 0;
  }

  .storage-status b,
  .storage-status small {
    display: block;
  }

  .storage-status small {
    margin-top: var(--cui-space-xxs);
    overflow: hidden;
    color: var(--cui-text-tertiary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .storage-metrics {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .storage-metrics div,
  .runtime-grid > div {
    padding: var(--cui-space-md);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 20%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-1));
  }

  .storage-metrics b,
  .runtime-grid b {
    display: block;
    margin-top: var(--cui-space-xs);
    color: var(--cui-primary);
    font-size: var(--cui-text-sm);
    font-variant-numeric: tabular-nums;
  }

  .storage-meter {
    height: 6px;
    background: var(--cui-surface-hover);
  }

  .storage-meter span {
    display: block;
    height: 100%;
    background: var(--cui-primary);
  }

  .storage-caption {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
  }

  .storage-empty {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 80%, transparent);
  }

  .storage-empty .material-icons {
    color: var(--cui-primary);
    font-size: 1.5rem;
  }

  .storage-empty b {
    display: block;
    color: var(--cui-text-primary);
    font-size: 0.85rem;
  }

  .storage-empty p {
    margin: 0.25rem 0 0;
    color: var(--cui-text-secondary);
    font-size: 0.76rem;
    line-height: 1.45;
  }

  .storage-link {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    margin-top: auto;
    padding: 0.55rem 0.9rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-0));
    color: var(--cui-primary);
    font: 700 0.72rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    text-decoration: none;
    text-transform: uppercase;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .storage-link:hover {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-0));
  }

  .storage-link .material-icons {
    font-size: 1rem;
  }

  .runtime-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--cui-space-sm);
    align-content: start;
  }

  .general-modal-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .modal-title {
    margin: 0;
    color: var(--cui-text-primary);
    font: 800 0.72rem/1 var(--cui-font-mono);
    letter-spacing: 0.1em;
  }

  .modal-sub {
    margin: var(--cui-space-xxs) 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .modal-body-copy {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: 0.82rem;
    line-height: 1.5;
  }

  .modal-body-copy strong {
    color: var(--cui-text-primary);
  }

  .close-btn {
    display: grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .close-btn:hover:not(:disabled) {
    color: var(--cui-text-primary);
  }

  .general-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .field-label {
    margin: 0;
    color: var(--cui-text-tertiary);
    font: 800 0.64rem/1 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .field-label .mono {
    float: right;
    color: var(--cui-primary);
  }

  .general-input {
    display: flex;
    align-items: center;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
  }

  .general-input:focus-within {
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 18%, transparent);
  }

  .key-reveal-box {
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
  }

  .general-input input {
    flex: 1;
    min-width: 0;
    padding: 0.7rem 0.8rem;
    border: 0;
    background: transparent;
    outline: 0;
    color: var(--cui-text-primary);
    font: var(--cui-text-sm) var(--cui-font-body);
  }

  .general-input input.mono-key-input {
    font-family: var(--cui-font-mono);
    font-size: 0.8rem;
  }

  .general-input button {
    display: grid;
    place-items: center;
    flex: 0 0 var(--cui-touch-min);
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    margin-right: var(--cui-space-xxs);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .general-input button:hover {
    color: var(--cui-primary);
  }

  .general-input .material-icons {
    font-size: 1rem;
  }

  .key-warning {
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 8%, var(--cui-surface-1));
    color: var(--cui-text-primary);
    font-size: 0.76rem;
    line-height: 1.45;
  }

  .general-form-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-sm);
  }

  .general-feedback,
  .general-error {
    margin: 0;
    font-size: var(--cui-text-xs);
  }

  .general-feedback {
    color: var(--cui-success);
  }

  .general-error {
    color: var(--cui-danger);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  @media (max-width: 1024px) {
    .auth-telemetry-grid,
    .runtime-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @media (max-width: 900px) {
    .general-bento-grid,
    .auth-details-split {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 768px) {
    .general-bento-grid {
      padding-bottom: var(--cui-space-md);
    }
    .general-card-body,
    .auth-hero-strip {
      padding: var(--cui-space-md);
    }
  }

  @media (max-width: 560px) {
    .provider-grid,
    .storage-metrics,
    .auth-telemetry-grid,
    .runtime-grid {
      grid-template-columns: 1fr;
    }
    .provider-tile {
      grid-template-columns: 52px minmax(0, 1fr) 44px;
    }
    .provider-logo {
      width: 52px;
      height: 52px;
    }
    .general-form-actions {
      flex-wrap: wrap;
      justify-content: flex-start;
    }
  }
</style>
