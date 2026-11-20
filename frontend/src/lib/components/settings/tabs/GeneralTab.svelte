<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import {
    systemStore,
    type MetadataProvider,
    type StorageStatus,
    type SystemHealth,
  } from '$lib/stores/system';
  import { authStore } from '$lib/stores/auth.svelte';
  import { formatDiskSize } from '$lib/stores/arr';
  import { toasts } from '$lib/stores/toasts';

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

  interface Props {
    metadataProviders: MetadataProvider[];
    storageStatus: StorageStatus | null;
    systemHealth: SystemHealth | null;
  }
  let { metadataProviders, storageStatus, systemHealth }: Props = $props();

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
    if (result.success) providerFeedback = result.message ?? '';
    else providerError = result.message ?? '';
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
      providerError = result.message ?? '';
      return;
    }
    toasts.success(result.message ?? '');
    closeProviderEditor();
  }

  // ── Password change ──
  let passwordModalOpen = $state(false);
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
      toasts.success('Password changed. Sign in again.');
      closePasswordModal();
      goto(resolve('/'));
    } catch (error) {
      passwordError = error instanceof Error ? error.message : 'Unable to change password.';
    } finally {
      changingPassword = false;
    }
  }
</script>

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
            ><img src={provider.logo} alt={provider.name} /></a
          >
          <div class="provider-copy">
            <b>{provider.name}</b>
            <span
              class="provider-status"
              class:connected={row.reachable === true}
              class:unavailable={row.reachable === false}
              role="status"
              ><span class="provider-status-dot" aria-hidden="true"></span>{row.reachable === true
                ? 'Connected'
                : row.reachable === false
                  ? 'Unavailable'
                  : row.configured
                    ? 'Configured'
                    : 'Not configured'}</span
            >
          </div>
          <Button
            class="metadata-edit"
            size="sm"
            variant="ghost"
            title={`Edit ${provider.name} metadata provider`}
            onclick={() => openProviderEditor(provider.id)}
            ><span class="material-icons" aria-hidden="true">edit</span><span class="sr-only"
              >Edit {provider.name} metadata provider</span
            ></Button
          >
        </article>
      {/each}
    </div>
    <p class="provider-attribution">
      This product uses the <a
        href="https://www.themoviedb.org"
        target="_blank"
        rel="noreferrer external">TMDB API</a
      >
      but is not endorsed or certified by TMDB. Metadata provided by
      <a href="https://thetvdb.com/subscribe" target="_blank" rel="noreferrer external">TheTVDB</a>.
    </p>
  </div>
</section>

<section class="bento-card bento-general" aria-labelledby="general-storage">
  <div class="bento-head cyan-accent">
    <span class="material-icons" aria-hidden="true">storage</span>
    <h2 id="general-storage">MOUNTED STORAGE</h2>
  </div>
  <div class="general-card-body storage-card">
    <div class="storage-status">
      <span class="material-icons" aria-hidden="true"
        >{storageStatus?.mounted
          ? storageStatus.read_only
            ? 'lock'
            : 'check_circle'
          : 'error'}</span
      >
      <div>
        <b>{storageStatus?.message || 'Checking storage'}</b><small class="mono"
          >{storageStatus?.path || '—'}</small
        >
      </div>
    </div>
    <div class="storage-metrics">
      <div>
        <small>AVAILABLE</small><b>{formatDiskSize(storageStatus?.available_bytes || 0)}</b>
      </div>
      <div><small>TOTAL</small><b>{formatDiskSize(storageStatus?.total_bytes || 0)}</b></div>
    </div>
    <div
      class="storage-meter"
      role="progressbar"
      aria-label="Storage used"
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={storageStatus?.used_percent || 0}
    >
      <span style={`width:${storageStatus?.used_percent || 0}%`}></span>
    </div>
    <small class="storage-caption">{storageStatus?.used_percent || 0}% used</small>
  </div>
</section>

<section class="bento-card bento-general" aria-labelledby="general-admin">
  <div class="bento-head cyan-accent">
    <span class="material-icons" aria-hidden="true">admin_panel_settings</span>
    <h2 id="general-admin">ADMINISTRATOR</h2>
  </div>
  <div class="general-card-body administrator-card">
    <div class="administrator-avatar" aria-hidden="true">
      <span class="material-icons">person</span>
    </div>
    <div class="administrator-copy">
      <small>ACTIVE IDENTITY</small><b>{authStore.session?.username || 'Unknown user'}</b
      ><Badge
        variant={authStore.session?.authenticated ? 'success' : 'warning'}
        noDot={false}
        >{authStore.session?.authenticated ? 'Authenticated' : 'Session unavailable'}</Badge
      >
    </div>
    <Button
      class="administrator-action"
      variant="ghost"
      icon="password"
      onclick={() => (passwordModalOpen = true)}>Change password</Button
    >
  </div>
</section>

<section class="bento-card bento-general" aria-labelledby="general-runtime">
  <div class="bento-head cyan-accent">
    <span class="material-icons" aria-hidden="true">monitor_heart</span>
    <h2 id="general-runtime">FLASHARR SERVICE</h2>
  </div>
  <div class="general-card-body runtime-grid">
    <div>
      <small>STATUS</small><b
        ><Badge
          variant={systemHealth?.status === 'ok' ? 'success' : 'danger'}
          noDot={false}
          >{systemHealth?.status === 'ok' ? 'Online' : 'Unavailable'}</Badge
        ></b
      >
    </div>
    <div><small>VERSION</small><b class="mono">{systemHealth?.version || 'Unknown'}</b></div>
  </div>
</section>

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
        <p class="modal-sub">All active sessions will be signed out.</p>
      </div>
      <button
        class="close-btn"
        aria-label="Close"
        disabled={changingPassword}
        onclick={closePasswordModal}><span class="material-icons">close</span></button
      >
    </div>
  {/snippet}
  <form
    class="general-form"
    onsubmit={(event) => {
      event.preventDefault();
      changePassword();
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
    <label class="field-label" for="administrator-new-password">NEW PASSWORD</label>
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
    {#if passwordError}<p class="general-error" role="alert">{passwordError}</p>{/if}
    <div class="general-form-actions">
      <Button variant="ghost" disabled={changingPassword} onclick={closePasswordModal}
        >Cancel</Button
      ><Button
        type="submit"
        loading={changingPassword}
        disabled={changingPassword ||
          !currentPassword ||
          newPassword.length < 12 ||
          !confirmPassword}>Change password</Button
      >
    </div>
  </form>
</Modal>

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
        <p class="modal-sub">Test before saving. Saved credentials apply server-wide.</p>
      </div>
      <button
        class="close-btn"
        aria-label="Close"
        disabled={savingProvider || testingProvider}
        onclick={closeProviderEditor}><span class="material-icons">close</span></button
      >
    </div>
  {/snippet}
  <form
    class="general-form"
    onsubmit={(event) => {
      event.preventDefault();
      saveProviderKey();
    }}
  >
    <p class="field-label">
      CURRENT KEY <span class="mono"
        >{editingProvider ? providerRow(editingProvider).maskedKey || 'Not configured' : ''}</span
      >
    </p>
    <label class="field-label" for="general-provider-key">NEW API KEY</label>
    <div class="general-input">
      <input
        id="general-provider-key"
        type={showProviderKey ? 'text' : 'password'}
        bind:value={providerKeyInput}
        placeholder="Paste a replacement key"
        autocomplete="off"
      /><button
        type="button"
        aria-label={showProviderKey ? 'Hide API key' : 'Reveal API key'}
        onclick={() => (showProviderKey = !showProviderKey)}
        ><span class="material-icons">{showProviderKey ? 'visibility_off' : 'visibility'}</span
        ></button
      >
    </div>
    {#if providerError}<p class="general-error" role="alert">
        {providerError}
      </p>{:else if providerFeedback}<p class="general-feedback" role="status">
        {providerFeedback}
      </p>{/if}
    <div class="general-form-actions">
      <Button
        size="sm"
        variant="ghost"
        disabled={savingProvider || testingProvider}
        onclick={closeProviderEditor}>Cancel</Button
      ><Button
        size="sm"
        variant="ghost"
        loading={testingProvider}
        disabled={savingProvider || testingProvider}
        onclick={testProviderKey}>Test</Button
      ><Button
        type="submit"
        size="sm"
        accent="var(--cui-gold)"
        loading={savingProvider}
        disabled={savingProvider || testingProvider || !providerKeyInput.trim()}>Save</Button
      >
    </div>
  </form>
</Modal>

<style>
  .general-settings {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-auto-rows: minmax(260px, auto);
    gap: var(--cui-space-md);
    max-width: 1180px;
    width: 100%;
    margin: 0 auto;
    padding-bottom: var(--cui-space-xl);
    overflow: auto;
  }

  .bento-general {
    --card-accent: var(--cui-primary);
    display: flex;
    min-width: 0;
    min-height: 0;
    flex-direction: column;
    border-color: color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    box-shadow:
      var(--cui-shadow-glass),
      inset 3px 0 color-mix(in srgb, var(--cui-primary) 70%, transparent);
  }

  .general-card-body {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
  }

  .mono {
    font-family: var(--cui-font-mono, monospace);
    font-size: 0.72rem;
  }

  .provider-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .provider-tile {
    display: grid;
    grid-template-columns: 64px minmax(0, 1fr) 44px;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
    min-height: 100px;
    padding: var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-2));
    box-sizing: border-box;
  }

  .provider-logo {
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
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
    font-size: var(--cui-text-md);
  }

  .provider-status {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    color: var(--cui-warning);
    font: 700 0.68rem/1 var(--cui-font-mono, monospace);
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
    border-radius: 50%;
    background: currentColor;
    box-shadow: 0 0 7px currentColor;
  }

  :global(.metadata-edit.flasharr-btn) {
    display: grid;
    width: 44px;
    min-width: 44px;
    height: 44px;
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
    font-size: 0.65rem;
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
    font-size: 2rem;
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
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, transparent);
  }

  .storage-metrics small,
  .runtime-grid small,
  .administrator-copy small {
    display: block;
    color: var(--cui-text-tertiary);
    font: 800 0.62rem/1 var(--cui-font-mono, monospace);
    letter-spacing: 0.08em;
  }

  .storage-metrics b,
  .runtime-grid b {
    display: block;
    margin-top: var(--cui-space-xs);
    color: var(--cui-primary);
    font-size: var(--cui-text-sm);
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
  }

  .administrator-card {
    display: grid;
    grid-template-columns: 72px minmax(0, 1fr);
    align-items: center;
  }

  .administrator-avatar {
    display: grid;
    width: 72px;
    height: 72px;
    place-items: center;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 9%, transparent);
    color: var(--cui-primary);
  }

  .administrator-avatar .material-icons {
    font-size: 2rem;
  }

  .administrator-copy {
    display: flex;
    min-width: 0;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--cui-space-xs);
  }

  .administrator-copy b {
    font-size: var(--cui-text-lg);
  }

  :global(.administrator-action.flasharr-btn) {
    grid-column: 1/-1;
    width: 100%;
    margin-top: auto;
  }

  .runtime-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-content: start;
  }

  .general-card-body.runtime-grid {
    padding: var(--cui-space-lg);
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
    font: 800 0.72rem/1 var(--cui-font-mono, monospace);
    letter-spacing: 0.1em;
  }

  .modal-sub {
    margin: var(--cui-space-xxs) 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .general-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .field-label {
    color: var(--cui-text-tertiary);
    font: 800 0.64rem/1 var(--cui-font-mono, monospace);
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
    border-color: var(--cui-gold);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-gold) 16%, transparent);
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

  .general-input button {
    display: grid;
    place-items: center;
    flex: 0 0 44px;
    width: 44px;
    height: 44px;
    margin-right: var(--cui-space-xs);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .general-input button:hover {
    color: var(--cui-gold);
  }

  .general-input .material-icons {
    font-size: 1rem;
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

  @media (max-width: 900px) {
    .general-settings {
      grid-template-columns: 1fr;
      grid-auto-rows: auto;
      overflow: visible;
    }
  }

  @media (max-width: 768px) {
    .general-settings {
      padding-bottom: var(--cui-space-lg);
    }
    .general-card-body {
      padding: var(--cui-space-md);
    }
  }

  @media (max-width: 520px) {
    .provider-grid {
      grid-template-columns: 1fr;
    }
    .provider-tile {
      grid-template-columns: 56px minmax(0, 1fr) 44px;
    }
    .provider-logo {
      width: 56px;
      height: 56px;
    }
    .storage-metrics,
    .runtime-grid {
      grid-template-columns: 1fr;
    }
    .general-form-actions {
      flex-wrap: wrap;
      justify-content: flex-start;
    }
  }
</style>
