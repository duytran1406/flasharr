<!-- Lucian UX/UI Prompt #185 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#185 -->
<!-- Lucian UX/UI Prompt #008 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#008 -->
<script lang="ts">
  import {
    Eye,
    KeyRound,
    LogOut,
    RefreshCw,
    Shield,
    ShieldCheck,
    Trash2,
    UserPlus,
    X,
  } from 'lucide-svelte';
  /**
   * Compact Authentication, Reverse-Proxy SSO & API Key Status Tiles + Modals
   * (`SecurityAccessCard.svelte`).
   * Eliminates the sprawling inline 6-cell CIDR diagnostic wall by presenting concise
   * status tiles (`AUTHENTICATION & TRUSTED REVERSE-PROXY SSO` + `Admin Header API Key`)
   * and opening focused `<Modal>` dialogs for SSO diagnostics, Password Change, and Key Rotation.
   */
  import { onMount, untrack } from 'svelte';
  import { Badge, Button, Modal, systemStatusBadge } from '@media-set/core-ui';
  import ApiKeyRotationVaultModal from '$lib/components/settings/ApiKeyRotationVaultModal.svelte';
  import { get } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { AuthConfigResponse } from '$lib/api/generated/AuthConfigResponse';
  import type { AuthModeDto } from '$lib/api/generated/AuthModeDto';
  import type { UserResponse } from '$lib/api/generated/UserResponse';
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
    stacked?: boolean;
  }

  let { initialAuthConfig = null, initialApiKeySet = null, stacked = false }: Props = $props();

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
    (authConfig && AUTH_MODE_META[authConfig.auth_mode]) ?? AUTH_MODE_META.builtin,
  );

  const proxyFailClosed = $derived(
    authConfig !== null &&
      authConfig.auth_mode !== 'builtin' &&
      (!authConfig.trusted_proxy_enabled ||
        !Array.isArray(authConfig.trusted_proxies) ||
        authConfig.trusted_proxies.length === 0),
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
    void loadViewerUsers();
  });

  // ── Read-only viewer accounts ──
  let allUsers = $state<UserResponse[]>([]);
  let loadingUsers = $state(false);
  let usersError = $state('');
  let createViewerOpen = $state(false);
  let viewerUsername = $state('');
  let viewerPassword = $state('');
  let creatingViewer = $state(false);
  let createViewerError = $state('');

  let resetTarget = $state<UserResponse | null>(null);
  let resetPassword = $state('');
  let resettingPassword = $state(false);
  let resetError = $state('');
  let deletingUserId = $state<number | null>(null);

  const viewerUsers = $derived(
    (Array.isArray(allUsers) ? allUsers : []).filter((u) => u && u.role === 'viewer'),
  );

  async function loadViewerUsers() {
    loadingUsers = true;
    usersError = '';
    try {
      const next = await authStore.listUsers();
      allUsers = Array.isArray(next) ? next : [];
    } catch (error) {
      usersError =
        error instanceof ApiError
          ? error.message
          : 'Unable to load viewer accounts. Check your administrator session.';
    } finally {
      loadingUsers = false;
    }
  }

  function openCreateViewer() {
    viewerUsername = '';
    viewerPassword = '';
    createViewerError = '';
    createViewerOpen = true;
  }

  function closeCreateViewer() {
    if (creatingViewer) return;
    createViewerOpen = false;
    viewerUsername = '';
    viewerPassword = '';
    createViewerError = '';
  }

  async function submitCreateViewer() {
    createViewerError = '';
    const trimmed = viewerUsername.trim();
    if (!trimmed) {
      createViewerError = 'Enter a username for the viewer account.';
      return;
    }
    if (viewerPassword.length < 12) {
      createViewerError = 'Password must be at least 12 characters.';
      return;
    }
    creatingViewer = true;
    try {
      const created = await authStore.createViewer(trimmed, viewerPassword);
      allUsers = [...allUsers, created];
      toasts.success(`View-only account "${created.username}" created.`);
      closeCreateViewer();
    } catch (error) {
      createViewerError =
        error instanceof Error ? error.message : 'Could not create viewer account.';
    } finally {
      creatingViewer = false;
    }
  }

  function openResetViewerPassword(user: UserResponse) {
    resetTarget = user;
    resetPassword = '';
    resetError = '';
  }

  function closeResetViewerPassword() {
    if (resettingPassword) return;
    resetTarget = null;
    resetPassword = '';
    resetError = '';
  }

  async function submitResetViewerPassword() {
    if (!resetTarget) return;
    resetError = '';
    if (resetPassword.length < 12) {
      resetError = 'Password must be at least 12 characters.';
      return;
    }
    resettingPassword = true;
    try {
      await authStore.resetViewerPassword(resetTarget.id, resetPassword);
      toasts.success(`Password updated for "${resetTarget.username}".`);
      closeResetViewerPassword();
    } catch (error) {
      resetError = error instanceof Error ? error.message : 'Could not reset viewer password.';
    } finally {
      resettingPassword = false;
    }
  }

  async function handleDeleteViewer(user: UserResponse) {
    if (deletingUserId !== null) return;
    deletingUserId = user.id;
    try {
      await authStore.deleteViewer(user.id);
      allUsers = allUsers.filter((u) => u.id !== user.id);
      toasts.success(`Viewer account "${user.username}" removed.`);
    } catch (error) {
      toasts.error(
        error instanceof Error ? error.message : `Could not remove "${user.username}".`,
      );
    } finally {
      deletingUserId = null;
    }
  }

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
  export function canChangePassword() {
    return localPasswordAllowed;
  }
  export function openPasswordDialog() {
    if (localPasswordAllowed) passwordModalOpen = true;
  }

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

<div class="security-tiles-grid" class:stacked>
  <!-- Tile 1: Authentication & Reverse-Proxy SSO -->
  <article class="bento-card security-tile" aria-labelledby="general-auth-sso">
    <div class="tile-head bento-head cyan-accent">
      <div class="head-lead">
        <ShieldCheck size={16} aria-hidden="true" />
        <h3 id="general-auth-sso">Authentication &amp; trusted proxy SSO</h3>
      </div>
      {#if authConfig}
        <Badge tone={activeModeMeta.badgeVariant} size="xs" dot>
          Mode: {authConfig.auth_mode}
        </Badge>
      {/if}
    </div>

    <div class="tile-body">
      <div class="pill-row">
        <strong class="user-name">{authStore.session?.username || 'Administrator'}</strong>
        {#if authConfig?.authenticated_via_proxy}
          <Badge tone="primary" size="xs" dot>
            SSO · {authConfig.proxy_user_header}
          </Badge>
        {:else if authStore.session?.authenticated}
          <Badge tone="success" size="xs" dot>Local session</Badge>
        {:else}
          <Badge tone="warning" size="xs" dot>Unverified</Badge>
        {/if}
        {#if proxyFailClosed}
          <Badge tone="danger" size="xs">Fail-closed</Badge>
        {/if}
      </div>
      <p class="tile-summary">{activeModeMeta.summary}</p>
      <div class="mini-posture-list">
        <div class="mini-posture-row">
          <small>Local sign-in</small>
          <b>{(authConfig?.local_auth_enabled ?? true) ? 'Enabled' : 'Disabled'}</b>
        </div>
        <div class="mini-posture-row">
          <small>Trusted CIDRs</small>
          <b>{authConfig?.trusted_proxies.length ?? 0} configured</b>
        </div>
      </div>
    </div>

    <div class="tile-foot">
      <Button variant="ghost" size="sm" onclick={() => (ssoModalOpen = true)}
        ><Shield size={16} aria-hidden="true" />
        SSO &amp; auth details
      </Button>
      <div class="foot-right">
        {#if !authConfig?.authenticated_via_proxy}
          <Button
            variant="primary"
            accent="var(--cui-danger)"
            size="sm"
            loading={signingOut}
            onclick={() => void handleSignOut()}
            ><LogOut size={16} aria-hidden="true" />
            Sign out
          </Button>
        {/if}
      </div>
    </div>
  </article>

  <!-- Tile 2: Admin Header API Key Vault -->
  <article class="bento-card security-tile" aria-labelledby="general-api-key-title">
    <div class="tile-head bento-head cyan-accent">
      <div class="head-lead">
        <KeyRound size={16} aria-hidden="true" />
        <h3 id="general-api-key-title">Admin header API key</h3>
      </div>
      {#if authConfig && !authConfig.api_key_auth_enabled}
        <Badge tone="warning" size="xs" dot>Disabled</Badge>
      {:else if apiKeySet === true}
        <Badge tone="success" size="xs" dot>Set · hashed</Badge>
      {:else if apiKeySet === false}
        <Badge tone="warning" size="xs" dot>Not set</Badge>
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
      <div class="mini-posture-list">
        <div class="mini-posture-row">
          <small>Header auth</small>
          <b>{(authConfig?.api_key_auth_enabled ?? true) ? 'Enabled' : 'Disabled'}</b>
        </div>
        <div class="mini-posture-row">
          <small>Key storage</small>
          <b>SHA-256</b>
        </div>
      </div>
    </div>

    <div class="tile-foot">
      <Button variant="ghost" size="sm" loading={loadingAuth} onclick={() => void loadAuthPosture()}
        ><RefreshCw size={16} aria-hidden="true" />
        Verify
      </Button>
      <Button
        variant="primary"
        size="sm"
        disabled={authConfig !== null && !authConfig.api_key_auth_enabled}
        onclick={openApiKeyModal}
        ><KeyRound size={16} aria-hidden="true" />
        Rotate API key
      </Button>
    </div>
  </article>

  <!-- Tile 3: View-only guest accounts -->
  <article
    class="bento-card security-tile viewer-accounts-tile"
    aria-labelledby="general-viewers-title"
  >
    <div class="tile-head bento-head cyan-accent">
      <div class="head-lead">
        <Eye size={16} aria-hidden="true" />
        <h3 id="general-viewers-title">View-only guest accounts</h3>
      </div>
      <Badge tone={viewerUsers.length > 0 ? 'info' : 'neutral'} size="xs">
        {viewerUsers.length} {viewerUsers.length === 1 ? 'viewer' : 'viewers'}
      </Badge>
    </div>

    <div class="tile-body">
      <p class="tile-summary">
        Share read-only access to Library, Discover, Downloads, Library Ops, Dubbing, and Smart
        Search previews. Grabbing releases, modifying settings, and viewing API keys are blocked by
        the server.
      </p>
      {#if usersError}
        <p class="form-error" role="alert">{usersError}</p>
      {:else if viewerUsers.length === 0}
        <p class="viewer-empty">No view-only guest accounts yet.</p>
      {:else}
        <div class="viewer-list" role="list" aria-label="View-only guest accounts">
          {#each viewerUsers as viewer (viewer.id)}
            {@const vBadge = systemStatusBadge('viewer')}
            <div class="viewer-row" role="listitem">
              <div class="viewer-identity">
                <strong class="user-name">{viewer.username}</strong>
                <Badge tone={vBadge.tone} size="xs" text={vBadge.label} />
              </div>
              <div class="viewer-actions">
                <Button
                  variant="ghost"
                  size="sm"
                  onclick={() => openResetViewerPassword(viewer)}
                >
                  <KeyRound size={14} aria-hidden="true" />
                  Reset password
                </Button>
                <Button
                  variant="danger"
                  size="sm"
                  iconOnly
                  disabled={deletingUserId === viewer.id}
                  aria-label={`Delete viewer ${viewer.username}`}
                  title={`Delete viewer ${viewer.username}`}
                  onclick={() => void handleDeleteViewer(viewer)}
                >
                  <Trash2 size={14} aria-hidden="true" />
                </Button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>

    <div class="tile-foot">
      <Button variant="ghost" size="sm" loading={loadingUsers} onclick={() => void loadViewerUsers()}>
        <RefreshCw size={15} aria-hidden="true" />
        Refresh
      </Button>
      <Button variant="primary" size="sm" onclick={openCreateViewer}>
        <UserPlus size={15} aria-hidden="true" />
        Create viewer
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
        <p class="modal-title">Authentication &amp; trusted proxy SSO</p>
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
        <X size={18} aria-hidden="true" />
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
        <small>Active auth mode</small>
        <b>{authConfig?.auth_mode ?? 'builtin'}</b>
        <span>{activeModeMeta.label}</span>
      </div>
      <div class="telemetry-cell">
        <small>Proxy identity header</small>
        <b><code>{authConfig?.proxy_user_header || 'Remote-User'}</code></b>
        <span>Authelia / Authentik</span>
      </div>
      <div class="telemetry-cell">
        <small>Local password sign-in</small>
        <b>{(authConfig?.local_auth_enabled ?? true) ? 'Enabled' : 'Disabled'}</b>
      </div>
      <div class="telemetry-cell">
        <small>Header API key auth</small>
        <b>{(authConfig?.api_key_auth_enabled ?? true) ? 'Enabled' : 'Disabled'}</b>
      </div>
    </div>

    <div class="cidr-box">
      <small>Trusted reverse-proxy CIDRS ({authConfig?.trusted_proxies.length ?? 0})</small>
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
        <p class="modal-title">Change password</p>
        <p class="modal-sub">Use at least 12 characters. Other browser sessions will sign out.</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close change password dialog"
        disabled={changingPassword}
        onclick={closePasswordModal}
      >
        <X size={18} aria-hidden="true" />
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
    <label class="field-label" for="administrator-current-password">Current password</label>
    <input
      id="administrator-current-password"
      class="cui-field text-input"
      name="current-password"
      type="password"
      bind:value={currentPassword}
      autocomplete="current-password"
      required
    />

    <label class="field-label" for="administrator-new-password">
      New password (at least 12 characters)
    </label>
    <input
      id="administrator-new-password"
      class="cui-field text-input"
      name="new-password"
      type="password"
      bind:value={newPassword}
      autocomplete="new-password"
      minlength="12"
      required
    />

    <label class="field-label" for="administrator-confirm-password">Confirm new password</label>
    <input
      id="administrator-confirm-password"
      class="cui-field text-input"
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
        Save password
      </Button>
    </div>
  {/snippet}
</Modal>

<Modal
  open={createViewerOpen}
  onClose={closeCreateViewer}
  maxWidth="460px"
  accent="var(--cui-primary)"
  ariaLabel="Create view-only guest account"
>
  {#snippet header()}
    <div class="modal-head">
      <div>
        <p class="modal-title">Create view-only viewer</p>
        <p class="modal-sub">
          Read-only access to Library, queue monitoring, and Smart Search preview.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close create viewer dialog"
        disabled={creatingViewer}
        onclick={closeCreateViewer}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <form
    class="modal-form"
    onsubmit={(event) => {
      event.preventDefault();
      void submitCreateViewer();
    }}
  >
    <label class="field-label" for="new-viewer-username">Username</label>
    <input
      id="new-viewer-username"
      class="cui-field text-input"
      type="text"
      bind:value={viewerUsername}
      autocomplete="off"
      placeholder="e.g. tester"
      required
    />

    <label class="field-label" for="new-viewer-password">Password (at least 12 characters)</label>
    <input
      id="new-viewer-password"
      class="cui-field text-input"
      type="password"
      bind:value={viewerPassword}
      autocomplete="new-password"
      minlength="12"
      required
    />

    {#if createViewerError}
      <p class="form-error" role="alert">{createViewerError}</p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="form-actions">
      <Button size="sm" variant="ghost" disabled={creatingViewer} onclick={closeCreateViewer}>
        Cancel
      </Button>
      <Button
        size="sm"
        loading={creatingViewer}
        disabled={creatingViewer || !viewerUsername.trim() || viewerPassword.length < 12}
        onclick={() => void submitCreateViewer()}
      >
        Create viewer
      </Button>
    </div>
  {/snippet}
</Modal>

<Modal
  open={resetTarget !== null}
  onClose={closeResetViewerPassword}
  maxWidth="460px"
  accent="var(--cui-primary)"
  ariaLabel="Reset viewer password"
>
  {#snippet header()}
    <div class="modal-head">
      <div>
        <p class="modal-title">Reset password · {resetTarget?.username ?? ''}</p>
        <p class="modal-sub">All active sessions for this viewer will be signed out.</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close reset viewer password dialog"
        disabled={resettingPassword}
        onclick={closeResetViewerPassword}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <form
    class="modal-form"
    onsubmit={(event) => {
      event.preventDefault();
      void submitResetViewerPassword();
    }}
  >
    <label class="field-label" for="reset-viewer-password">
      New password (at least 12 characters)
    </label>
    <input
      id="reset-viewer-password"
      class="cui-field text-input"
      type="password"
      bind:value={resetPassword}
      autocomplete="new-password"
      minlength="12"
      required
    />

    {#if resetError}
      <p class="form-error" role="alert">{resetError}</p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="form-actions">
      <Button
        size="sm"
        variant="ghost"
        disabled={resettingPassword}
        onclick={closeResetViewerPassword}
      >
        Cancel
      </Button>
      <Button
        size="sm"
        loading={resettingPassword}
        disabled={resettingPassword || resetPassword.length < 12}
        onclick={() => void submitResetViewerPassword()}
      >
        Update password
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .security-tiles-grid {
    display: grid;
    flex: 1;
    min-height: 0;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-md);
    align-items: stretch;
  }

  .security-tiles-grid.stacked {
    grid-template-columns: 1fr;
    flex: none;
  }

  .security-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-width: 0;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-card, 8px);
    background: var(--cui-surface-2);
  }

  .tile-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-bottom: 1px solid var(--cui-line);
  }

  .head-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .head-lead :global(svg) {
    color: var(--cui-primary);
    font-size: var(--cui-text-lg);
    flex-shrink: 0;
  }

  .head-lead h3 {
    margin: 0;
    font: 700 var(--cui-text-sm)/1.25 var(--cui-font-heading);
    letter-spacing: -0.01em;
    color: var(--cui-text-primary);
  }

  .tile-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: 16px 18px;
  }

  .security-tiles-grid.stacked .tile-body {
    padding: 14px 18px;
  }

  .mini-posture-list {
    display: flex;
    flex-direction: column;
    margin-top: auto;
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-line);
  }

  .mini-posture-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 7px 0;
  }

  .mini-posture-row + .mini-posture-row {
    border-top: 1px dashed color-mix(in srgb, var(--cui-line) 72%, transparent);
  }

  .mini-posture-row small {
    color: var(--cui-text-tertiary);
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
  }

  .mini-posture-row b {
    color: var(--cui-text-primary);
    font: 700 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .pill-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .user-name {
    overflow-wrap: anywhere;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .hdr-pill {
    padding: 2px 7px;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-line);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }

  .tile-summary {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .tile-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: 11px 18px;
    border-top: 1px solid var(--cui-line);
    background: transparent;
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
    font: 700 var(--cui-text-xl)/1.25 var(--cui-font-heading);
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
    border-radius: var(--cui-radius-control);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 42%, var(--cui-line));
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
    gap: var(--cui-space-xxs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
  }

  .telemetry-cell small,
  .cidr-box small,
  .field-label {
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }

  .telemetry-cell b {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .telemetry-cell span,
  .cidr-empty {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .cidr-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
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

  .viewer-accounts-tile {
    grid-column: 1 / -1;
  }

  .viewer-empty {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }

  .viewer-list {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--cui-line);
  }

  .viewer-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: 8px 0;
    border-bottom: 1px dashed color-mix(in srgb, var(--cui-line) 72%, transparent);
  }

  .viewer-identity,
  .viewer-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 768px) {
    .security-tiles-grid,
    .telemetry-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
