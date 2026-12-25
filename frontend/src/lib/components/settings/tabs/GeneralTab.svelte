<!-- Lucian UX/UI Prompt #389 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#389 -->
<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import {
    ArrowLeftRight,
    RefreshCw,
    Zap,
    CircleCheck,
    Lock,
    CircleAlert,
    User,
    LockKeyhole,
    Database,
    HardDrive,
    Activity,
    KeyRound,
    Layers,
  } from 'lucide-svelte';
  import { authStore } from '$lib/stores/auth.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { formatDiskSize, type LibraryOverview } from '$lib/stores/arr';
  import { resolve } from '$app/paths';
  import { Badge, Button } from '@media-set/core-ui';
  import ExpandingPanels, {
    type ExpandingPanelItem,
  } from '$lib/components/ui/ExpandingPanels.svelte';
  import StorageMeter from '$lib/components/ui/StorageMeter.svelte';
  import LibraryRulesBridgeCard from '$lib/components/settings/LibraryRulesBridgeCard.svelte';
  import MediaMetadataCard from '$lib/components/settings/MediaMetadataCard.svelte';
  import SecurityAccessCard from '$lib/components/settings/SecurityAccessCard.svelte';
  import SystemDoctorPanel from '$lib/components/settings/SystemDoctorPanel.svelte';
  import AccountsTab from '$lib/components/settings/tabs/AccountsTab.svelte';
  import type { AuthConfigResponse } from '$lib/api/generated/AuthConfigResponse';
  import {
    isRealtimeConnected,
    realtimeConnectionIndicator,
    type MetadataProvider,
    type StorageStatus,
    type SystemHealth,
    type TorBoxProfile,
    type TorBoxSettings,
  } from '$lib/stores/system';

  interface Props {
    metadataProviders: MetadataProvider[];
    storageStatus: StorageStatus | null;
    systemHealth: SystemHealth | null;
    libraryOverview?: LibraryOverview | null;
    initialAuthConfig?: AuthConfigResponse | null;
    initialApiKeySet?: boolean | null;
    requestedPanelId?: string | null;
    torboxConfig?: TorBoxSettings | null;
    torboxAccountProfile?: TorBoxProfile | null;
    onReloadAccounts?: () => Promise<void>;
    onRefresh?: () => Promise<void> | void;
  }

  let {
    metadataProviders,
    storageStatus,
    systemHealth,
    libraryOverview = null,
    initialAuthConfig = null,
    initialApiKeySet = null,
    requestedPanelId = null,
    torboxConfig = null,
    torboxAccountProfile = null,
    onReloadAccounts = async () => {},
    onRefresh,
  }: Props = $props();
  let security = $state<SecurityAccessCard>();

  const configuredMetadataCount = $derived(metadataProviders.filter((p) => p.configured).length);
  const totalTrackedTitles = $derived(
    libraryOverview ? libraryOverview.movie_count + libraryOverview.series_count : null,
  );
  const localPasswordAllowed = $derived(
    initialAuthConfig === null || initialAuthConfig.local_auth_enabled,
  );

  let showPasswordDrawer = $state(false);
  let currentPassword = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');
  let changingPassword = $state(false);
  let passwordError = $state('');

  function cancelPasswordChange() {
    if (changingPassword) return;
    showPasswordDrawer = false;
    currentPassword = '';
    newPassword = '';
    confirmPassword = '';
    passwordError = '';
  }

  async function handleChangePassword(event: SubmitEvent) {
    event.preventDefault();
    passwordError = '';
    if (newPassword !== confirmPassword) {
      passwordError = 'New passwords do not match. Enter the same password twice.';
      return;
    }
    changingPassword = true;
    try {
      await authStore.changePassword(currentPassword, newPassword);
      currentPassword = '';
      newPassword = '';
      confirmPassword = '';
      showPasswordDrawer = false;
      toasts.success('Password updated. Other active sessions were signed out.');
    } catch (error) {
      passwordError =
        error instanceof Error
          ? error.message
          : 'Unable to update password. Verify your current password and try again.';
    } finally {
      changingPassword = false;
    }
  }

  const generalPanels = $derived<ExpandingPanelItem[]>([
    {
      id: 'system',
      title: 'System & Health',
      summary:
        'Monitor Flasharr server health, live WebSocket status, and run System Doctor diagnostics.',
      statusText: !systemHealth
        ? 'Unknown'
        : systemHealth.status === 'ok'
          ? 'Online'
          : 'Unavailable',
      accent: 'var(--cui-info)',
      bg: 'radial-gradient(80% 70% at 18% 0%, color-mix(in srgb, var(--cui-info) 12%, transparent), transparent 68%)',
    },
    {
      id: 'storage',
      title: 'Storage & Media',
      summary: 'Inspect mounted library volumes alongside TMDB and TheTVDB metadata providers.',
      statusText: storageStatus
        ? `${storageStatus.used_percent}% used · ${configuredMetadataCount}/2`
        : `${configuredMetadataCount}/2 ready`,
      accent: 'var(--cui-primary)',
      bg: 'radial-gradient(80% 70% at 18% 0%, color-mix(in srgb, var(--cui-primary) 13%, transparent), transparent 68%)',
    },
    {
      id: 'accounts',
      title: 'Accounts',
      summary:
        'Manage Fshare VIP & TorBox provider accounts, administrator password, SSO posture, and API keys.',
      statusText: authStore.session?.authenticated
        ? initialApiKeySet
          ? 'Verified · Key set'
          : 'Authenticated'
        : 'Session unavailable',
      accent: 'var(--cui-secondary)',
      bg: 'radial-gradient(80% 70% at 18% 0%, color-mix(in srgb, var(--cui-secondary) 11%, transparent), transparent 68%)',
    },
    {
      id: 'library',
      title: 'Library & Automation',
      summary:
        'Jump to quality profiles, TRaSH presets, watchlists, notifications, setup wizard, and Arr migration.',
      statusText: totalTrackedTitles !== null ? `${totalTrackedTitles} titles` : '4 shortcuts',
      accent: 'var(--cui-gold)',
      bg: 'radial-gradient(80% 70% at 18% 0%, color-mix(in srgb, var(--cui-gold) 12%, transparent), transparent 68%)',
    },
  ]);
</script>

<div
  id="settings-tabpanel-general"
  class="settings-panel general-panel"
  role="tabpanel"
  aria-label="General settings"
>
  <div class="general-settings">
    <ExpandingPanels
      items={generalPanels}
      ariaLabel="General settings sections"
      initialActiveId="system"
      requestedActiveId={requestedPanelId}
      fillHeight
    >
      {#snippet panelIcon(panelId)}
        {#if panelId === 'system'}
          <Activity size={18} aria-hidden="true" />
        {:else if panelId === 'storage'}
          <HardDrive size={18} aria-hidden="true" />
        {:else if panelId === 'accounts'}
          <KeyRound size={18} aria-hidden="true" />
        {:else if panelId === 'library'}
          <Layers size={18} aria-hidden="true" />
        {/if}
      {/snippet}

      {#snippet panelContent(panelId)}
        {#if panelId === 'system'}
          <div class="workspace-split system-split">
            <SystemDoctorPanel showAllChecks />
            <section
              class="sub-card stretch-card"
              id="general-runtime"
              aria-label="Core service telemetry"
            >
              <div class="sub-card-head">
                <Activity size={16} aria-hidden="true" />
                <h3>Core service</h3>
                <div class="sub-card-head-end">
                  <Badge
                    variant={!systemHealth
                      ? 'default'
                      : systemHealth.status === 'ok'
                        ? 'success'
                        : 'danger'}
                    size="xs"
                    noDot={false}
                  >
                    {!systemHealth
                      ? 'Unknown'
                      : systemHealth.status === 'ok'
                        ? 'Online'
                        : 'Unavailable'}
                  </Badge>
                </div>
              </div>

              <div class="kv-stack">
                <div class="kv-row">
                  <span>Status</span>
                  <b>
                    {!systemHealth
                      ? 'Unknown'
                      : systemHealth.status === 'ok'
                        ? 'Healthy'
                        : 'Unavailable'}
                  </b>
                </div>
                <div class="kv-row">
                  <span>Version</span>
                  <span class="version-pill mono">{systemHealth?.version || 'Unknown'}</span>
                </div>
                <div class="kv-row">
                  <span>Realtime /api/ws</span>
                  <Badge
                    variant={$isRealtimeConnected ? 'success' : 'warning'}
                    size="xs"
                    noDot={false}
                  >
                    {$realtimeConnectionIndicator.text}
                  </Badge>
                </div>
                <div class="kv-row">
                  <span>Metadata</span>
                  <b class="mono">{configuredMetadataCount}/2 ready</b>
                </div>
                {#if totalTrackedTitles !== null}
                  <div class="kv-row">
                    <span>Tracked library</span>
                    <b class="mono">{totalTrackedTitles.toLocaleString()} titles</b>
                  </div>
                {/if}
              </div>

              {#if onRefresh}
                <div class="card-foot-action">
                  <Button
                    size="sm"
                    variant="primary"
                    accent="var(--cui-info)"
                    width="100%"
                    onclick={() => {
                      void onRefresh();
                    }}
                  >
                    <RefreshCw size={15} aria-hidden="true" />
                    Sync all
                  </Button>
                </div>
              {/if}
            </section>
          </div>
        {:else if panelId === 'storage'}
          <div class="general-panel-section split-two">
            <section
              class="sub-card stretch-card"
              id="general-storage"
              aria-label="Mounted storage"
            >
              <div class="sub-card-head">
                <HardDrive size={16} aria-hidden="true" />
                <h3>Mounted storage</h3>
              </div>
              <div class="storage-status">
                {#if !storageStatus?.mounted}<CircleAlert
                    size={22}
                    aria-hidden="true"
                  />{:else if storageStatus.read_only}<Lock
                    size={22}
                    aria-hidden="true"
                  />{:else}<CircleCheck size={22} aria-hidden="true" />{/if}
                <div>
                  <b>{storageStatus?.message || 'Checking storage'}</b>
                  <small class="mono storage-path">{storageStatus?.path || '—'}</small>
                </div>
              </div>
              {#if storageStatus}
                <StorageMeter
                  title="Volume breakdown"
                  totalBytes={storageStatus.total_bytes}
                  usedBytes={storageStatus.used_bytes}
                  availableBytes={storageStatus.available_bytes}
                  moviesBytes={libraryOverview?.movies_size_on_disk ?? 0}
                  seriesBytes={libraryOverview?.series_size_on_disk ?? 0}
                />
                <div class="storage-metrics storage-metrics-3">
                  <div>
                    <small>Used</small>
                    <b>{formatDiskSize(storageStatus.used_bytes || 0)}</b>
                  </div>
                  <div>
                    <small>Available</small>
                    <b>{formatDiskSize(storageStatus.available_bytes || 0)}</b>
                  </div>
                  <div>
                    <small>Total</small>
                    <b>{formatDiskSize(storageStatus.total_bytes || 0)}</b>
                  </div>
                </div>
              {:else}
                <a class="configure-link" href={resolve('/arr/settings')}>Configure Folders</a>
              {/if}
            </section>

            <section
              class="sub-card stretch-card"
              id="general-metadata"
              aria-label="Metadata providers"
            >
              <div class="sub-card-head">
                <Database size={16} aria-hidden="true" />
                <h3>Metadata providers</h3>
                <div class="sub-card-head-end">
                  <Badge variant={configuredMetadataCount === 2 ? 'success' : 'warning'} size="xs">
                    {configuredMetadataCount}/2 ready
                  </Badge>
                </div>
              </div>
              <MediaMetadataCard {metadataProviders} />
            </section>
          </div>
        {:else if panelId === 'accounts'}
          <div class="accounts-cockpit">
            <div class="accounts-col">
              <AccountsTab
                embedded
                {torboxConfig}
                {torboxAccountProfile}
                onReload={onReloadAccounts}
              />
            </div>

            <div class="security-col">
              <section
                class="admin-disclosure-card"
                class:is-open={showPasswordDrawer}
                id="general-admin"
                aria-label="Administrator identity and optional password change"
              >
                <div class="admin-disclosure-bar">
                  <div class="admin-identity">
                    <div class="administrator-avatar" aria-hidden="true">
                      <User size={20} aria-hidden="true" />
                    </div>
                    <div class="administrator-copy">
                      <small>Active administrator</small>
                      <div class="strip-badges">
                        <b>{authStore.session?.username || 'Unknown user'}</b>
                        <Badge
                          variant={authStore.session?.authenticated ? 'success' : 'warning'}
                          size="xs"
                          noDot={false}
                        >
                          {authStore.session?.authenticated
                            ? 'Authenticated'
                            : 'Session unavailable'}
                        </Badge>
                      </div>
                    </div>
                  </div>

                  {#if localPasswordAllowed}
                    <button
                      type="button"
                      class="pw-disclosure-btn"
                      aria-expanded={showPasswordDrawer}
                      aria-controls="inline-password-drawer"
                      onclick={() => {
                        if (showPasswordDrawer) cancelPasswordChange();
                        else showPasswordDrawer = true;
                      }}
                    >
                      <LockKeyhole size={14} aria-hidden="true" />
                      <span>Change password</span>
                      <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
                    </button>
                  {:else}
                    <Badge variant="info" size="xs">SSO Managed</Badge>
                  {/if}
                </div>

                {#if localPasswordAllowed}
                  <div
                    id="inline-password-drawer"
                    class="pw-drawer-collapse"
                    class:is-open={showPasswordDrawer}
                    inert={!showPasswordDrawer ? true : undefined}
                  >
                    <div class="pw-drawer-inner">
                      <form class="inline-password-form" onsubmit={handleChangePassword}>
                        <div class="inline-pw-grid">
                          <div class="inline-pw-field">
                            <label for="administrator-current-password">Current password</label>
                            <input
                              id="administrator-current-password"
                              class="cui-field text-input"
                              name="current-password"
                              type="password"
                              bind:value={currentPassword}
                              autocomplete="current-password"
                              required
                            />
                          </div>
                          <div class="inline-pw-field">
                            <label for="administrator-new-password"
                              >New password (min 12 chars)</label
                            >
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
                          </div>
                          <div class="inline-pw-field">
                            <label for="administrator-confirm-password">Confirm new password</label>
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
                          </div>
                        </div>

                        {#if passwordError}
                          <p class="inline-pw-error" role="alert">{passwordError}</p>
                        {/if}

                        <div class="pw-drawer-actions">
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={changingPassword}
                            onclick={cancelPasswordChange}
                          >
                            Cancel
                          </Button>
                          <Button
                            type="submit"
                            size="sm"
                            variant="primary"
                            accent="var(--cui-secondary)"
                            loading={changingPassword}
                            disabled={changingPassword ||
                              !currentPassword ||
                              newPassword.length < 12 ||
                              !confirmPassword}
                          >
                            <LockKeyhole size={15} aria-hidden="true" />
                            Save password
                          </Button>
                        </div>
                      </form>
                    </div>
                  </div>
                {/if}
              </section>
              <SecurityAccessCard
                bind:this={security}
                stacked
                {initialAuthConfig}
                {initialApiKeySet}
              />
            </div>
          </div>
        {:else if panelId === 'library'}
          <div class="workspace-split library-split">
            <LibraryRulesBridgeCard />
            <section class="sub-card stretch-card" aria-labelledby="onboarding-heading">
              <div class="sub-card-head">
                <Zap size={16} aria-hidden="true" />
                <h3 id="onboarding-heading">Runtime &amp; onboarding</h3>
              </div>
              <p class="runtime-note">
                Re-run guided onboarding or import legacy Sonarr / Radarr libraries and existing
                disk folders any time.
              </p>
              {#if libraryOverview}
                <div class="kv-stack">
                  <div class="kv-row">
                    <span>Movies tracked</span>
                    <b class="mono">{libraryOverview.movie_count.toLocaleString()}</b>
                  </div>
                  <div class="kv-row">
                    <span>Series tracked</span>
                    <b class="mono">{libraryOverview.series_count.toLocaleString()}</b>
                  </div>
                </div>
              {/if}
              <div class="foot-links-stack">
                <Button
                  size="sm"
                  variant="primary"
                  accent="var(--cui-gold)"
                  width="100%"
                  href={resolve('/settings?tab=migration' as '/settings')}
                >
                  <ArrowLeftRight size={15} aria-hidden="true" />
                  Migrate from Arr Suite
                </Button>
                <Button
                  size="sm"
                  variant="primary"
                  accent="var(--cui-primary)"
                  width="100%"
                  href={resolve('/setup?reconfigure=1' as '/setup')}
                >
                  <Zap size={15} aria-hidden="true" />
                  Setup wizard
                </Button>
                {#if onRefresh}
                  <Button
                    size="sm"
                    variant="primary"
                    accent="var(--cui-info)"
                    width="100%"
                    onclick={() => {
                      void onRefresh();
                    }}
                  >
                    <RefreshCw size={15} aria-hidden="true" />
                    Sync all
                  </Button>
                {/if}
              </div>
            </section>
          </div>
        {/if}
      {/snippet}
    </ExpandingPanels>
  </div>
</div>

<style>
  .general-panel {
    flex: 1;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
    display: flex;
    flex-direction: column;
  }

  .general-settings {
    width: 100%;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
  }

  .general-panel-section {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .workspace-split {
    display: grid;
    grid-template-columns: minmax(0, 1.55fr) minmax(260px, 0.78fr);
    gap: var(--cui-space-md);
    align-items: stretch;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  .workspace-split.system-split {
    flex: 1 1 0;
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }

  .workspace-split.library-split {
    grid-template-columns: minmax(0, 1.65fr) minmax(260px, 0.78fr);
  }

  .accounts-cockpit {
    display: grid;
    grid-template-columns: minmax(0, 1.25fr) minmax(320px, 0.95fr);
    gap: var(--cui-space-md);
    align-items: stretch;
    flex: 1 1 0;
    height: 100%;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .accounts-col,
  .security-col {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-inline-end: 4px;
    scrollbar-gutter: stable;
  }

  .admin-disclosure-card {
    display: flex;
    flex-direction: column;
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-line));
    clip-path: var(--cui-chamfer-sm);
    background: linear-gradient(
      145deg,
      color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-2)),
      color-mix(in srgb, var(--cui-surface-2) 92%, transparent) 60%
    );
    transition: border-color var(--cui-duration-base) var(--cui-ease-out);
  }

  .admin-disclosure-card.is-open {
    border-color: color-mix(in srgb, var(--cui-secondary) 55%, var(--cui-line));
  }

  .admin-disclosure-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm) var(--cui-space-md);
    padding: 16px 20px;
  }

  .admin-identity {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .pw-disclosure-btn {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px 6px 14px;
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 38%, var(--cui-line));
    clip-path: var(--cui-chamfer-xs);
    background: color-mix(in srgb, var(--cui-surface-1) 86%, transparent);
    color: var(--cui-text-primary);
    font: 700 var(--cui-text-xs)/1 var(--cui-font-mono);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .pw-disclosure-btn:hover {
    border-color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 12%, var(--cui-surface-2));
  }

  .pw-disclosure-btn:focus-visible {
    outline: 2px solid var(--cui-secondary);
    outline-offset: 2px;
  }

  .pw-drawer-collapse {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.42s var(--cui-ease-out);
  }

  .pw-drawer-collapse.is-open {
    grid-template-rows: 1fr;
  }

  .pw-drawer-inner {
    overflow: hidden;
    min-height: 0;
  }

  .inline-password-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: 16px 20px 18px;
    border-top: 1px solid var(--cui-line);
  }

  .inline-pw-grid {
    display: grid;
    grid-template-columns: 1fr;
    gap: var(--cui-space-xs);
  }

  .inline-pw-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .inline-pw-field label {
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
  }

  .inline-pw-field input {
    width: 100%;
    box-sizing: border-box;
  }

  .inline-pw-error {
    margin: 0;
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }

  .pw-drawer-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  .split-two {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-md);
    align-items: stretch;
    flex: 1;
    min-height: 0;
  }

  .administrator-copy small {
    display: block;
    color: var(--cui-text-tertiary);
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
  }

  .strip-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    margin-top: 3px;
  }

  .strip-badges b {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .version-pill {
    display: inline-flex;
    align-items: center;
    padding: 2px 8px;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .runtime-note {
    color: var(--cui-text-secondary);
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }

  .kv-stack {
    display: flex;
    flex-direction: column;
    gap: 0;
  }

  .kv-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 10px 0;
    font-size: var(--cui-text-sm);
  }

  .kv-row:not(:last-child) {
    border-bottom: 1px solid var(--cui-line);
  }

  .kv-row > span:first-child {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .kv-row > b {
    color: var(--cui-text-primary);
    font-variant-numeric: tabular-nums;
  }

  .card-foot-action,
  .foot-links-stack {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-line);
  }

  .sub-card {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    min-width: 0;
    padding: 20px;
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background: color-mix(in srgb, var(--cui-surface-2) 80%, transparent);
  }

  .stretch-card {
    height: 100%;
    min-height: 0;
  }

  .sub-card-head {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding-bottom: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line);
    color: var(--cui-primary);
  }

  .sub-card-head-end {
    margin-inline-start: auto;
    display: inline-flex;
    align-items: center;
  }

  .sub-card-head h3 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 700 var(--cui-text-sm)/1.25 var(--cui-font-heading);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
  }

  .storage-status {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .storage-status > :global(svg) {
    width: 22px;
    height: 22px;
    flex: none;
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
    color: var(--cui-text-tertiary);
    overflow-wrap: anywhere;
    line-height: 1.4;
  }

  .storage-metrics {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
    margin-top: auto;
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-line);
  }

  .storage-metrics-3 {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .storage-metrics > div + div {
    padding-inline-start: var(--cui-space-md);
    border-inline-start: 1px solid var(--cui-glass-border);
  }

  .storage-metrics small {
    display: block;
    color: var(--cui-text-tertiary);
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
  }

  .storage-metrics b {
    display: block;
    margin-top: var(--cui-space-xxs);
    color: var(--cui-primary);
    font: 600 var(--cui-text-lg)/1.25 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .configure-link {
    color: var(--cui-primary);
    font-size: var(--cui-text-sm);
    text-decoration: underline;
  }

  .administrator-avatar {
    display: grid;
    width: 44px;
    height: 44px;
    flex: none;
    clip-path: var(--cui-chamfer-xs);
    place-items: center;
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
    color: var(--cui-secondary);
  }

  .administrator-copy {
    min-width: 0;
  }

  @media (max-width: 1180px) {
    .accounts-cockpit {
      grid-template-columns: 1fr;
      height: auto;
      overflow: visible;
    }

    .accounts-col,
    .security-col {
      overflow: visible;
      padding-inline-end: 0;
    }
  }

  @media (max-width: 1080px) {
    .workspace-split,
    .workspace-split.system-split,
    .workspace-split.library-split,
    .split-two {
      grid-template-columns: 1fr;
      height: auto;
      overflow: visible;
    }
  }

  @media (max-width: 900px) {
    .inline-pw-grid {
      grid-template-columns: 1fr;
    }

    .general-panel,
    .general-settings {
      overflow: visible;
      flex: none;
    }

    .general-settings {
      padding-bottom: var(--cui-space-md);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pw-drawer-collapse,
    .admin-disclosure-card,
    .pw-disclosure-btn {
      transition: none;
    }
  }
</style>
