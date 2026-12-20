<!-- Lucian UX/UI Prompt #185 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#185 -->
<!-- Lucian UX/UI Prompt #008 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#008 -->
<script lang="ts">
  /**
   * Compact Authentication, Reverse-Proxy SSO & API Key Status Tiles + Modals
   * (`SecurityAccessCard.svelte`).
   * Eliminates the sprawling inline 6-cell CIDR diagnostic wall by presenting concise
   * status tiles (`AUTHENTICATION & TRUSTED REVERSE-PROXY SSO` + `Admin Header API Key`)
   * and opening focused `<Modal>` dialogs for SSO diagnostics, Password Change, and Key Rotation.
   */
  import { onMount, untrack } from 'svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import ApiKeyRotationVaultModal from '$lib/components/settings/ApiKeyRotationVaultModal.svelte';
  import { get } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { AuthConfigResponse } from '$lib/api/generated/AuthConfigResponse';
  import type { AuthModeDto } from '$lib/api/generated/AuthModeDto';
  import { authStore } from '$lib/stores/auth.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';

  const AUTH_MODE_META: Record<
    AuthModeDto,
    { label: string; badgeVariant: 'primary' | 'success' | 'info'; summary: string }
  > = {
    builtin: {
      label: 'Built-in Password & API Key',
      badgeVariant: 'info',
      summary:
        'Protected by encrypted browser session cookies and header API keys (X-Api-Key or Bearer).',
    },
    trusted_proxy: {
      label: 'Trusted Reverse-Proxy SSO',
      badgeVariant: 'primary',
      summary:
        'Sign-in delegated to Authelia / Authentik identity header verified against trusted proxy CIDRs.',
    },
    hybrid: {
      label: 'Hybrid (Reverse-Proxy SSO + Local Sign-in)',
      badgeVariant: 'success',
      summary:
        'Accepts CIDR-verified reverse-proxy SSO headers alongside local password sessions and API keys.',
    },
  };

  interface Props {
    initialAuthConfig?: AuthConfigResponse | null;
    initialApiKeySet?: boolean | null;
  }

  let { initialAuthConfig = null, initialApiKeySet = null }: Props = $props();

  let authConfig = $state<AuthConfigResponse | null>(untrack(() => initialAuthConfig));
  let apiKeySet = $state<boolean | null>(untrack(() => initialApiKeySet));
  let loadingAuth = $state(false);
  let authLoadError = $state('');
  let ssoModalOpen = $state(false);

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
            : 'Unable to load authentication settings. Check server connectivity and retry.';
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
  let apiKeyError = $state('');

  function openApiKeyModal() {
    apiKeyModalOpen = true;
    rotatedApiKey = '';
    apiKeyError = '';
  }

  function closeApiKeyModal() {
    if (rotatingApiKey) return;
    apiKeyModalOpen = false;
    rotatedApiKey = '';
    apiKeyError = '';
  }

  async function handleRotateApiKey() {
    rotatingApiKey = true;
    apiKeyError = '';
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

  async function copyRotatedApiKey(key: string): Promise<boolean> {
    if (!key) return false;
    const ok = await copyToClipboard(key);
    if (ok) toasts.success('Admin API key copied to clipboard.');
    else toasts.error('Clipboard access unavailable. Select and copy the key manually.');
    return ok;
  }

  // ── Session sign-out & Password change ──
  let signingOut = $state(false);
  let passwordModalOpen = $state(false);
  let currentPassword = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');
  let changingPassword = $state(false);
  let passwordError = $state('');

  async function handleSignOut() {
    if (signingOut) return;
    signingOut = true;
    try {
      await authStore.logout();
    } finally {
      signingOut = false;
    }
  }

  function closePasswordModal() {
    if (changingPassword) return;
    passwordModalOpen = false;
    currentPassword = newPassword = confirmPassword = passwordError = '';
  }

  async function changePassword() {
    passwordError = '';
    if (newPassword !== confirmPassword) {
      passwordError = 'New passwords do not match. Enter the same password twice.';
      return;
    }
    changingPassword = true;
    try {
      await authStore.changePassword(currentPassword, newPassword);
      changingPassword = false;
      toasts.success('Password updated. Other active sessions were signed out.');
      closePasswordModal();
    } catch (error) {
      passwordError =
        error instanceof Error
          ? error.message
          : 'Unable to update password. Verify your current password and try again.';
    } finally {
      changingPassword = false;
    }
  }
</script>

<div class="security-tiles-grid">
  <!-- Tile 1: Authentication & Reverse-Proxy SSO -->
  <article class="security-tile" aria-labelledby="general-auth-sso">
    <div class="tile-head">
      <div class="head-lead">
        <span class="material-icons" aria-hidden="true">verified_user</span>
        <h3 id="general-auth-sso">AUTHENTICATION &amp; TRUSTED REVERSE-PROXY SSO</h3>
      </div>
      {#if authConfig}
        <Badge variant={activeModeMeta.badgeVariant} size="xs" noDot={false}>
          MODE: {authConfig.auth_mode.toUpperCase()}
        </Badge>
      {/if}
    </div>

    <div class="tile-body">
      <div class="pill-row">
        <strong class="user-name">{authStore.session?.username || 'Administrator'}</strong>
        {#if authConfig?.authenticated_via_proxy}
          <Badge variant="primary" size="xs" noDot={false}>
            SSO · {authConfig.proxy_user_header}
          </Badge>
        {:else if authStore.session?.authenticated}
          <Badge variant="success" size="xs" noDot={false}>LOCAL SESSION</Badge>
        {:else}
          <Badge variant="warning" size="xs" noDot={false}>UNVERIFIED</Badge>
        {/if}
        {#if proxyFailClosed}
          <Badge variant="danger" size="xs">FAIL-CLOSED</Badge>
        {/if}
      </div>
      <p class="tile-summary">{activeModeMeta.summary}</p>
    </div>

    <div class="tile-foot">
      <Button variant="ghost" size="sm" icon="shield" onclick={() => (ssoModalOpen = true)}>
        SSO &amp; Auth Details
      </Button>
      <div class="foot-right">
        <Button
          variant="secondary"
          size="sm"
          icon="password"
          disabled={!localPasswordAllowed}
          onclick={() => (passwordModalOpen = true)}
        >
          Password
        </Button>
        {#if !authConfig?.authenticated_via_proxy}
          <Button
            variant="danger"
            size="sm"
            icon="logout"
            loading={signingOut}
            onclick={() => void handleSignOut()}
          >
            Sign Out
          </Button>
        {/if}
      </div>
    </div>
  </article>

  <!-- Tile 2: Admin Header API Key Vault -->
  <article class="security-tile" aria-labelledby="general-api-key-title">
    <div class="tile-head">
      <div class="head-lead">
        <span class="material-icons" aria-hidden="true">vpn_key</span>
        <h3 id="general-api-key-title">ADMIN HEADER API KEY</h3>
      </div>
      {#if authConfig && !authConfig.api_key_auth_enabled}
        <Badge variant="warning" size="xs" noDot={false}>DISABLED</Badge>
      {:else if apiKeySet === true}
        <Badge variant="success" size="xs" noDot={false}>SET · HASHED</Badge>
      {:else if apiKeySet === false}
        <Badge variant="warning" size="xs" noDot={false}>NOT SET</Badge>
      {/if}
    </div>

    <div class="tile-body">
      <div class="pill-row">
        <code class="hdr-pill">X-Api-Key</code>
        <code class="hdr-pill">Authorization: Bearer</code>
      </div>
      <p class="tile-summary">
        Authenticates Homepage widgets, scripts, and external Arr clients via HTTP headers (never
        URL query strings).
      </p>
    </div>

    <div class="tile-foot">
      <Button
        variant="ghost"
        size="sm"
        icon="refresh"
        loading={loadingAuth}
        onclick={() => void loadAuthPosture()}
      >
        Verify
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon="vpn_key"
        disabled={authConfig !== null && !authConfig.api_key_auth_enabled}
        onclick={openApiKeyModal}
      >
        Rotate API Key
      </Button>
    </div>
  </article>
</div>

<!-- Reverse-Proxy SSO & Auth Telemetry Modal -->
<Modal
  open={ssoModalOpen}
  onClose={() => (ssoModalOpen = false)}
  maxWidth="660px"
  accent="var(--cui-primary)"
  ariaLabel="Authentication & Reverse-Proxy SSO Diagnostics"
>
  {#snippet header()}
    <div class="modal-head">
      <div>
        <p class="modal-title">AUTHENTICATION &amp; TRUSTED REVERSE-PROXY SSO</p>
        <p class="modal-sub">
          Session channels, Authelia / Authentik identity header, and CIDR verification.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close SSO diagnostics"
        onclick={() => (ssoModalOpen = false)}
      >
        <span class="material-icons">close</span>
      </button>
    </div>
  {/snippet}

  <div class="sso-modal-stack">
    {#if authLoadError}
      <p class="form-error" role="alert">{authLoadError}</p>
    {/if}

    {#if proxyFailClosed}
      <div class="fail-closed-box" role="status">
        <strong>Reverse-Proxy Fail-Closed Active:</strong>
        <code>FLASHARR_AUTH_MODE={authConfig?.auth_mode}</code> is set without any
        <code>FLASHARR_TRUSTED_PROXIES</code> CIDRs. Forwarded SSO headers are ignored until CIDRs are
        configured.
      </div>
    {/if}

    <div class="telemetry-grid">
      <div class="telemetry-cell">
        <small>ACTIVE AUTH MODE</small>
        <b>{authConfig?.auth_mode ?? 'builtin'}</b>
        <span>{activeModeMeta.label}</span>
      </div>
      <div class="telemetry-cell">
        <small>PROXY IDENTITY HEADER</small>
        <b><code>{authConfig?.proxy_user_header || 'Remote-User'}</code></b>
        <span>Authelia / Authentik</span>
      </div>
      <div class="telemetry-cell">
        <small>LOCAL PASSWORD SIGN-IN</small>
        <b>{(authConfig?.local_auth_enabled ?? true) ? 'Enabled' : 'Disabled'}</b>
      </div>
      <div class="telemetry-cell">
        <small>HEADER API KEY AUTH</small>
        <b>{(authConfig?.api_key_auth_enabled ?? true) ? 'Enabled' : 'Disabled'}</b>
      </div>
    </div>

    <div class="cidr-box">
      <small>TRUSTED REVERSE-PROXY CIDRS ({authConfig?.trusted_proxies.length ?? 0})</small>
      {#if authConfig && authConfig.trusted_proxies.length > 0}
        <div class="cidr-chips">
          {#each authConfig.trusted_proxies as cidr (cidr)}
            <code class="hdr-pill">{cidr}</code>
          {/each}
        </div>
      {:else}
        <p class="cidr-empty">
          No trusted proxy CIDRs configured (<code>FLASHARR_TRUSTED_PROXIES</code>). Forwarded proxy
          headers are ignored so direct LAN clients cannot spoof identity.
        </p>
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <div class="form-actions">
      <Button variant="primary" size="sm" onclick={() => (ssoModalOpen = false)}>Close</Button>
    </div>
  {/snippet}
</Modal>

<ApiKeyRotationVaultModal
  open={apiKeyModalOpen}
  apiKeySet={Boolean(apiKeySet)}
  rotating={rotatingApiKey}
  rotatedKey={rotatedApiKey}
  errorMessage={apiKeyError}
  onClose={closeApiKeyModal}
  onRotate={handleRotateApiKey}
  onCopy={copyRotatedApiKey}
/>

<Modal
  open={passwordModalOpen}
  onClose={closePasswordModal}
  maxWidth="480px"
  accent="var(--cui-primary)"
  ariaLabel="Change administrator password"
>
  {#snippet header()}
    <div class="modal-head">
      <div>
        <p class="modal-title">CHANGE PASSWORD</p>
        <p class="modal-sub">Use at least 12 characters. Other browser sessions will sign out.</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close change password dialog"
        disabled={changingPassword}
        onclick={closePasswordModal}
      >
        <span class="material-icons">close</span>
      </button>
    </div>
  {/snippet}

  <form
    id="change-password-form"
    class="modal-form"
    onsubmit={(event) => {
      event.preventDefault();
      void changePassword();
    }}
  >
    <label class="field-label" for="administrator-current-password">CURRENT PASSWORD</label>
    <input
      id="administrator-current-password"
      class="text-input"
      name="current-password"
      type="password"
      bind:value={currentPassword}
      autocomplete="current-password"
      required
    />

    <label class="field-label" for="administrator-new-password">
      NEW PASSWORD (AT LEAST 12 CHARACTERS)
    </label>
    <input
      id="administrator-new-password"
      class="text-input"
      name="new-password"
      type="password"
      bind:value={newPassword}
      autocomplete="new-password"
      minlength="12"
      required
    />

    <label class="field-label" for="administrator-confirm-password">CONFIRM NEW PASSWORD</label>
    <input
      id="administrator-confirm-password"
      class="text-input"
      name="confirm-password"
      type="password"
      bind:value={confirmPassword}
      autocomplete="new-password"
      minlength="12"
      required
    />

    {#if passwordError}
      <p class="form-error" role="alert">{passwordError}</p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="form-actions">
      <Button size="sm" variant="ghost" disabled={changingPassword} onclick={closePasswordModal}>
        Cancel
      </Button>
      <Button
        size="sm"
        loading={changingPassword}
        disabled={changingPassword ||
          !currentPassword ||
          newPassword.length < 12 ||
          !confirmPassword}
        onclick={() => void changePassword()}
      >
        Save Password
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .security-tiles-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .security-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-width: 0;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    background: var(--cui-glass);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .tile-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.45rem;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
      transparent 75%
    );
  }

  .head-lead {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }

  .head-lead .material-icons {
    color: var(--cui-primary);
    font-size: 1.1rem;
    flex-shrink: 0;
  }

  .head-lead h3 {
    margin: 0;
    font: 800 0.72rem/1.2 var(--cui-font-heading);
    letter-spacing: 0.08em;
    color: var(--cui-text-primary);
  }

  .tile-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.85rem 1rem;
  }

  .pill-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .user-name {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .hdr-pill {
    padding: 2px 7px;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
  }

  .tile-summary {
    margin: 0;
    font-size: 0.74rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .tile-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: 0.65rem 1rem;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 65%, transparent);
  }

  .foot-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  /* ── Modals ── */
  .modal-head {
    display: flex;
    flex: 1;
    width: 100%;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .modal-title {
    margin: 0;
    color: var(--cui-text-primary);
    font: 800 0.76rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.1em;
  }

  .modal-sub {
    margin: 0.25rem 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .sso-modal-stack,
  .modal-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .fail-closed-box {
    padding: var(--cui-space-sm);
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 10%, var(--cui-surface-2));
    font-size: var(--cui-text-xs);
    line-height: 1.45;
  }

  .telemetry-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .telemetry-cell,
  .cidr-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .telemetry-cell small,
  .cidr-box small,
  .field-label {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .telemetry-cell b {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .telemetry-cell span,
  .cidr-empty {
    margin: 0;
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .cidr-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .text-input {
    min-height: var(--cui-touch-min);
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
  }

  .form-error {
    margin: 0;
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .form-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 768px) {
    .security-tiles-grid,
    .telemetry-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
