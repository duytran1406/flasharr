<script lang="ts">
  import { onMount } from 'svelte';
  import { get as getStoreValue } from 'svelte/store';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { get as apiGet, post as apiPost } from '$lib/api/client';
  import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
  import { accountStore } from '$lib/stores/account.svelte';
  import {
    systemStore,
    downloadSettings,
    torboxSettings,
    type TorBoxProfile,
    type TorBoxSettings,
  } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import SwitchAccountModal from '$lib/components/SwitchAccountModal.svelte';
  import { formatProfileDate, type AccountRow } from './settingsShared.svelte';

  interface EnrichedAccountRow extends AccountRow {
    instanceId?: string;
    transportLabel: string;
    healthMessage: string;
    latencyMs: number | null;
    healthy: boolean | null;
  }

  interface Props {
    torboxConfig: TorBoxSettings | null;
    torboxAccountProfile: TorBoxProfile | null;
    onReload: () => Promise<void>;
  }

  let { torboxConfig, torboxAccountProfile, onReload }: Props = $props();

  let addAccountOpen = $state(false);
  let pendingRemoval = $state<EnrichedAccountRow | null>(null);
  let removingAccount = $state(false);
  let refreshingAccountId = $state<string | null>(null);
  let accountActionResult = $state<{ id: string; message: string } | null>(null);

  let pluginInstances = $state<PluginInstanceDto[]>([]);
  let providerStatuses = $state<ProviderStatusDto[]>([]);

  const configuredSegments = $derived(
    Math.min(16, Math.max(1, $downloadSettings?.segments_per_file || 4)),
  );

  async function syncProviderInstances() {
    const [instResult, statusResult] = await Promise.allSettled([
      apiGet<PluginInstanceDto[]>('/api/plugin-instances'),
      apiGet<ProviderStatusDto[]>('/api/providers/status'),
    ]);
    if (instResult.status === 'fulfilled') {
      pluginInstances = instResult.value;
    }
    if (statusResult.status === 'fulfilled') {
      providerStatuses = statusResult.value;
    }
  }

  onMount(() => {
    void syncProviderInstances();
  });

  async function reloadAll() {
    await Promise.allSettled([onReload(), syncProviderInstances()]);
  }

  function parseTorBoxPlan(healthMessage: string, fallbackPlan?: string): string {
    if (fallbackPlan && fallbackPlan !== 'Profile unavailable') return fallbackPlan;
    const match = healthMessage.match(/plan\s+([^\s.]+)/i);
    if (match?.[1]) return `Plan ${match[1]}`;
    return 'Cached Debrid';
  }

  const rows = $derived.by((): EnrichedAccountRow[] => {
    const fshareRows: EnrichedAccountRow[] = accountStore.listFormatted.map((account) => {
      const inst = pluginInstances.find(
        (item) => item.plugin === 'fshare' && String(item.settings.email ?? '') === account.email,
      );
      const status = providerStatuses.find(
        (item) =>
          item.plugin === 'fshare' &&
          ((inst && item.instance_id === inst.id) || item.name === account.email),
      );
      return {
        id: `fshare:${account.email}`,
        instanceId: inst?.id,
        provider: 'fshare',
        email: account.email,
        plan: account.rank,
        expiry: account.expiry,
        active: account.is_active && status?.last_check?.healthy !== false,
        subtitle: 'Fshare.vn Direct VIP Hosting',
        transportLabel: `1..16-WORKER HTTP (${configuredSegments} ACTIVE)`,
        healthMessage: status?.last_check?.message || 'Credentials stored encrypted',
        latencyMs: status?.last_check?.latency_ms ?? null,
        healthy: status?.last_check ? status.last_check.healthy : null,
      };
    });

    const torboxInstances = pluginInstances.filter((item) => item.plugin === 'torbox');
    const torboxFromInstances: EnrichedAccountRow[] = torboxInstances.map((inst) => {
      const status = providerStatuses.find(
        (item) => item.instance_id === inst.id || item.plugin === 'torbox',
      );
      const keySet = inst.secrets.some((secret) => secret.name === 'api_key' && secret.set);
      const healthMsg =
        status?.last_check?.message ||
        (keySet ? 'API key stored encrypted · api.torbox.app' : 'API key missing');
      const healthy = status?.last_check ? status.last_check.healthy : null;

      return {
        id: `torbox:${inst.id}`,
        instanceId: inst.id,
        provider: 'torbox',
        email: torboxAccountProfile?.email || inst.name || 'TorBox Cached Debrid',
        plan: parseTorBoxPlan(healthMsg, torboxAccountProfile?.plan),
        expiry: torboxAccountProfile?.premium_expires_at
          ? formatProfileDate(torboxAccountProfile.premium_expires_at)
          : keySet
            ? 'Encrypted Key Set'
            : 'Key Missing',
        active: inst.enabled && keySet && healthy !== false,
        subtitle: 'TorBox Cached Torrent & Magnet Debrid',
        profile: torboxAccountProfile,
        transportLabel: `1..16-WORKER HTTP (${configuredSegments} ACTIVE)`,
        healthMessage: healthMsg,
        latencyMs: status?.last_check?.latency_ms ?? null,
        healthy,
      };
    });

    const fallbackTorBoxRows: EnrichedAccountRow[] =
      torboxFromInstances.length === 0 && torboxConfig?.enabled && torboxConfig.api_key
        ? [
            {
              id: 'torbox',
              provider: 'torbox',
              email: torboxAccountProfile?.email || 'TorBox Cached Debrid',
              plan: torboxAccountProfile?.plan || 'Cached Debrid',
              expiry: torboxAccountProfile?.premium_expires_at
                ? formatProfileDate(torboxAccountProfile.premium_expires_at)
                : 'Encrypted Key Set',
              active: true,
              subtitle: 'TorBox Cached Torrent & Magnet Debrid',
              profile: torboxAccountProfile,
              transportLabel: `1..16-WORKER HTTP (${configuredSegments} ACTIVE)`,
              healthMessage: 'API key configured · api.torbox.app',
              latencyMs: null,
              healthy: null,
            },
          ]
        : [];

    return [...fshareRows, ...torboxFromInstances, ...fallbackTorBoxRows];
  });

  async function removeAccount() {
    if (!pendingRemoval) return;
    removingAccount = true;
    try {
      const result =
        pendingRemoval.provider === 'fshare'
          ? await accountStore.logout(pendingRemoval.email)
          : await systemStore.clearTorBoxSettings();
      if (result.success) {
        toasts.success(result.message || 'Account removed.');
        pendingRemoval = null;
        await reloadAll();
      } else {
        toasts.error(result.message || 'Could not remove account.');
      }
    } catch {
      toasts.error('Network error while removing account. Check server connectivity and retry.');
    } finally {
      removingAccount = false;
    }
  }

  async function refreshAccount(account: EnrichedAccountRow) {
    refreshingAccountId = account.id;
    accountActionResult = null;
    try {
      let success = false;
      let message = '';

      if (account.provider === 'fshare') {
        const result = await accountStore.refresh(account.email);
        success = result.success;
        message =
          result.message ||
          (result.success ? 'Fshare VIP session verified.' : 'Could not verify Fshare session.');
      } else if (account.instanceId) {
        const check = await apiPost<HealthCheckDto>(
          `/api/plugin-instances/${encodeURIComponent(account.instanceId)}/test`,
        );
        success = check.healthy;
        message =
          check.message ||
          (check.healthy ? 'TorBox debrid connection verified.' : 'TorBox health check failed.');
      } else {
        const result = await systemStore.testTorBoxConnection({
          ...getStoreValue(torboxSettings),
          enabled: true,
        });
        success = result.success;
        message =
          result.message ||
          (result.success ? 'TorBox debrid connection verified.' : 'TorBox health check failed.');
      }

      accountActionResult = { id: account.id, message };
      if (success) toasts.success(message);
      else toasts.error(message);
    } catch (error) {
      const message =
        error instanceof Error
          ? error.message
          : `Network error: ${account.provider} could not be verified.`;
      accountActionResult = { id: account.id, message };
      toasts.error(message);
    } finally {
      refreshingAccountId = null;
      await reloadAll();
    }
  }
</script>

<div class="accounts-layout">
  <!-- Embedded Segmented HTTP Engine Architecture Callout -->
  <section class="bento-card engine-banner" aria-labelledby="accounts-engine-heading">
    <div class="engine-halftone" aria-hidden="true"></div>
    <div class="engine-copy">
      <div class="engine-title-row">
        <span class="material-icons" aria-hidden="true">bolt</span>
        <h2 id="accounts-engine-heading">
          PREMIUM HOST &amp; DEBRID ACCOUNTS · EMBEDDED 1..16-WORKER SEGMENTED HTTP ENGINE
        </h2>
      </div>
      <p>
        Both <strong>Fshare VIP</strong> hosted file/folder links and
        <strong>TorBox</strong> cached torrent/magnet streams resolve to direct HTTPS links and
        transfer through Flasharr's embedded <code>1..16</code>-worker segmented HTTP engine (<code
          >HTTP Range</code
        >
        byte-splitting with dynamic slow-tail reassignment). Credentials are stored encrypted at rest.
      </p>
    </div>
    <div class="engine-controls">
      <div class="worker-pill" title="Configured in Download Config">
        <small>ACTIVE HTTP WORKERS</small>
        <b>{configuredSegments} / 16 PER FILE</b>
      </div>
      <Button
        class="account-add-button"
        variant="primary"
        icon="add"
        onclick={() => (addAccountOpen = true)}
      >
        Add Account
      </Button>
    </div>
  </section>

  <!-- Provider Account Cards -->
  <div class="account-list" aria-live="polite">
    {#each rows as account (account.id)}
      <article
        class="account-row-card"
        class:torbox-account={account.provider === 'torbox'}
        class:inactive={!account.active}
      >
        <div class="account-halftone" aria-hidden="true"></div>

        <div class="account-top-meta">
          <div class="account-badges">
            <Badge
              variant={account.healthy === false
                ? 'danger'
                : account.active
                  ? account.provider === 'torbox'
                    ? 'success'
                    : 'primary'
                  : 'warning'}
              noDot={false}
            >
              {account.healthy === false
                ? 'CHECK FAILED'
                : account.active
                  ? 'ACTIVE'
                  : 'UNVERIFIED'}
            </Badge>
            <span class="provider-chip">
              {account.provider === 'fshare' ? 'FSHARE VIP HOST' : 'TORBOX CACHED DEBRID'}
            </span>
            <span class="transport-chip">
              <span class="material-icons" aria-hidden="true">alt_route</span>
              {account.transportLabel}
            </span>
          </div>

          {#if account.latencyMs !== null}
            <span class="latency-tag">{account.latencyMs} ms</span>
          {/if}
        </div>

        <div class="account-main-grid">
          <div class="account-provider">
            <img
              src={account.provider === 'fshare'
                ? '/images/logo_fshare.png'
                : '/images/logo_torbox.png'}
              alt={account.provider === 'fshare' ? 'Fshare logo' : 'TorBox logo'}
            />
            {#if account.active}
              <span class="account-online-dot" aria-label="Online"></span>
            {/if}
          </div>

          <div class="account-identity">
            <div class="account-email">{account.email}</div>
            <small>{account.subtitle}</small>
            <p class="account-health-note">{account.healthMessage}</p>
          </div>

          <div class="account-detail account-plan-detail">
            <span>TIER / PLAN</span>
            <b class="account-plan">{account.plan}</b>
          </div>

          <div class="account-detail account-expiry-detail">
            <span>{account.provider === 'fshare' ? 'VIP EXPIRY' : 'CREDENTIAL'}</span>
            <b class="account-expiry">{account.expiry}</b>
          </div>

          <div class="account-actions">
            <Button
              class="account-icon-action"
              variant="ghost"
              size="sm"
              title={account.provider === 'fshare'
                ? 'Verify Fshare VIP session'
                : 'Test TorBox cached debrid connection'}
              disabled={refreshingAccountId === account.id}
              onclick={() => void refreshAccount(account)}
            >
              <span class="material-icons" aria-hidden="true">
                {refreshingAccountId === account.id
                  ? 'sync'
                  : account.provider === 'fshare'
                    ? 'refresh'
                    : 'wifi_tethering'}
              </span>
              <span class="sr-only">
                {account.provider === 'fshare'
                  ? 'Verify Fshare VIP session'
                  : 'Test TorBox cached debrid connection'}
              </span>
            </Button>
            <Button
              class="account-icon-action danger"
              variant="danger"
              size="sm"
              title={account.provider === 'fshare'
                ? 'Remove Fshare account'
                : 'Remove TorBox configuration'}
              disabled={refreshingAccountId === account.id}
              onclick={() => (pendingRemoval = account)}
            >
              <span class="material-icons" aria-hidden="true">delete</span>
              <span class="sr-only">
                {account.provider === 'fshare'
                  ? 'Remove Fshare account'
                  : 'Remove TorBox configuration'}
              </span>
            </Button>
          </div>
        </div>

        {#if refreshingAccountId === account.id}
          <p class="account-action-status" role="status">Running provider health check…</p>
        {:else if accountActionResult?.id === account.id}
          <p class="account-action-status" role="status">{accountActionResult.message}</p>
        {/if}
      </article>
    {:else}
      <section class="empty-state">
        <div class="empty-icon" aria-hidden="true">
          <span class="material-icons">vpn_key</span>
        </div>
        <h3>No Fshare VIP or TorBox debrid accounts configured</h3>
        <p>
          Connect an <strong>Fshare VIP</strong> account for high-speed Vietnamese direct link and
          folder downloads, or a <strong>TorBox</strong> account for instant cached torrent/magnet
          streams. Both providers run on Flasharr's embedded <code>1..16</code>-worker segmented
          HTTP engine.
        </p>
        <div class="empty-capabilities">
          <span>
            <span class="material-icons" aria-hidden="true">cloud_download</span>
            Fshare VIP Direct Links &amp; Folders
          </span>
          <span>
            <span class="material-icons" aria-hidden="true">flash_on</span>
            TorBox Instant Cached Debrid
          </span>
          <span>
            <span class="material-icons" aria-hidden="true">tune</span>
            1..16 Segmented HTTP Workers
          </span>
        </div>
        <Button
          class="account-add-button"
          variant="primary"
          icon="add"
          onclick={() => (addAccountOpen = true)}
        >
          Add Account
        </Button>
      </section>
    {/each}
  </div>
</div>

<SwitchAccountModal
  open={addAccountOpen}
  onclose={() => (addAccountOpen = false)}
  onswitched={() => {
    void reloadAll();
  }}
/>

<Modal
  open={!!pendingRemoval}
  onClose={() => !removingAccount && (pendingRemoval = null)}
  maxWidth="420px"
  accent="var(--cui-danger)"
  ariaLabel="Remove account"
>
  {#snippet header()}
    <p class="remove-modal-title">
      REMOVE {pendingRemoval?.provider === 'torbox' ? 'TORBOX' : 'FSHARE'} ACCOUNT
    </p>
  {/snippet}
  <p class="remove-modal-copy">
    {pendingRemoval?.provider === 'torbox'
      ? 'Remove the encrypted TorBox API key? Cached debrid resolution will be unavailable until configured again.'
      : `Remove ${pendingRemoval?.email}? Direct Fshare VIP downloads will stop using these credentials immediately.`}
  </p>
  <div class="remove-modal-actions">
    <Button
      size="sm"
      variant="ghost"
      disabled={removingAccount}
      onclick={() => (pendingRemoval = null)}
    >
      Cancel
    </Button>
    <Button size="sm" variant="danger" loading={removingAccount} onclick={removeAccount}>
      Remove
    </Button>
  </div>
</Modal>

<style>
  .accounts-layout {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    max-width: 1220px;
    width: 100%;
    margin: 0 auto;
    padding-bottom: var(--cui-space-lg);
  }

  .engine-banner {
    position: relative;
    overflow: hidden;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
    background: linear-gradient(
      125deg,
      color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-2)) 0%,
      var(--cui-surface-1) 72%
    );
    box-shadow: var(--cui-shadow-glass);
  }

  .engine-halftone {
    position: absolute;
    inset: 0;
    pointer-events: none;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 58%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 58%);
  }

  .engine-copy {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    flex: 1 1 520px;
    min-width: 0;
  }

  .engine-title-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .engine-title-row .material-icons {
    color: var(--cui-primary);
    font-size: 1.2rem;
  }

  .engine-title-row h2 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 800 0.78rem/1.3 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .engine-copy p {
    margin: 0;
    max-width: 65ch;
    color: var(--cui-text-secondary);
    font-size: 0.82rem;
    line-height: 1.5;
    text-wrap: pretty;
  }

  .engine-copy strong,
  .empty-state strong {
    color: var(--cui-text-primary);
  }

  .engine-copy code,
  .empty-state code {
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.74rem;
  }

  .engine-controls {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .worker-pill {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0.45rem 0.75rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    background: var(--cui-surface-0);
  }

  .worker-pill small {
    color: var(--cui-text-tertiary);
    font: 800 0.58rem/1 var(--cui-font-mono);
    letter-spacing: 0.09em;
  }

  .worker-pill b {
    color: var(--cui-primary);
    font: 800 0.78rem/1.1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  :global(.account-add-button.flasharr-btn) {
    min-height: var(--cui-touch-min);
    padding-inline: 1.15rem;
    font-size: 0.8rem;
    font-weight: 800;
  }

  .account-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .account-row-card {
    --account-accent: var(--cui-gold);
    position: relative;
    isolation: isolate;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md) var(--cui-space-lg);
    border: 1px solid color-mix(in srgb, var(--account-accent) 34%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    background: linear-gradient(
      115deg,
      color-mix(in srgb, var(--account-accent) 8%, var(--cui-surface-1)) 0%,
      var(--cui-surface-1) 68%
    );
    box-shadow: var(--cui-shadow-glass);
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-slow) var(--cui-ease-standard);
  }

  .torbox-account {
    --account-accent: var(--cui-secondary);
  }

  .account-halftone {
    position: absolute;
    z-index: -1;
    inset: 0;
    opacity: 0.035;
    background-image: radial-gradient(circle, var(--account-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    mask-image: linear-gradient(90deg, var(--cui-surface-0) 0%, transparent 65%);
    -webkit-mask-image: linear-gradient(90deg, var(--cui-surface-0) 0%, transparent 65%);
    pointer-events: none;
  }

  .account-row-card.inactive {
    opacity: 0.78;
  }

  .account-row-card:hover {
    transform: translateY(-2px);
    border-color: color-mix(in srgb, var(--account-accent) 72%, var(--cui-glass-border));
    box-shadow: var(--cui-shadow-glass-hover);
  }

  .account-top-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding-bottom: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .account-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .provider-chip,
  .transport-chip,
  .latency-tag {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.22rem 0.55rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
    font: 700 0.64rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    font-variant-numeric: tabular-nums;
  }

  .transport-chip {
    border-color: color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
    color: var(--cui-primary);
  }

  .transport-chip .material-icons {
    font-size: 0.85rem;
  }

  .account-main-grid {
    display: grid;
    grid-template-columns: 48px minmax(0, 1.6fr) minmax(0, 0.8fr) minmax(0, 0.9fr) auto;
    align-items: center;
    gap: var(--cui-space-md);
  }

  .account-provider {
    position: relative;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
  }

  .account-provider img {
    max-width: 34px;
    max-height: 34px;
    object-fit: contain;
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--account-accent) 65%, transparent));
  }

  .account-online-dot {
    position: absolute;
    right: -3px;
    bottom: -3px;
    width: 10px;
    height: 10px;
    border: 2px solid var(--cui-surface-1);
    border-radius: var(--cui-radius-full);
    background: var(--cui-success);
    box-shadow: 0 0 8px var(--cui-success);
  }

  .account-identity {
    min-width: 0;
  }

  .account-email {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
  }

  .account-identity small,
  .account-detail span {
    display: block;
    color: var(--cui-text-tertiary);
    font: 700 0.62rem/1.4 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .account-health-note {
    margin: 0.2rem 0 0;
    color: var(--cui-text-secondary);
    font-size: 0.74rem;
    line-height: 1.35;
  }

  .account-detail {
    padding: 0.45rem 0.75rem;
    border: 1px solid color-mix(in srgb, var(--account-accent) 22%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-surface-0) 75%, transparent);
    min-width: 0;
  }

  .account-detail b {
    display: block;
    margin-top: 0.2rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--account-accent);
    font-family: var(--cui-font-mono);
    font-size: 0.84rem;
    font-variant-numeric: tabular-nums;
  }

  .account-actions {
    display: flex;
    gap: var(--cui-space-xs);
    justify-self: end;
  }

  .account-actions :global(.account-icon-action) {
    display: grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    min-width: var(--cui-touch-min);
    padding: 0;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
  }

  .account-actions :global(.account-icon-action:hover:not(:disabled)) {
    border-color: var(--account-accent);
    color: var(--account-accent);
  }

  .account-actions :global(.account-icon-action.danger:hover:not(:disabled)) {
    border-color: var(--cui-danger);
    color: var(--cui-danger);
  }

  .account-actions :global(.account-icon-action:disabled) {
    opacity: 0.55;
    cursor: wait;
  }

  .account-actions :global(.account-icon-action) :global(.material-icons) {
    font-size: 1rem;
  }

  .account-action-status {
    margin: 0;
    padding-top: var(--cui-space-xxs);
    border-top: 1px solid var(--cui-glass-border);
    color: var(--cui-primary);
    font: 600 0.7rem/1.35 var(--cui-font-mono);
  }

  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--cui-space-md);
    text-align: center;
    padding: var(--cui-space-xxl) var(--cui-space-lg);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass);
    color: var(--cui-text-secondary);
  }

  .empty-icon {
    display: grid;
    width: 64px;
    height: 64px;
    place-items: center;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-0));
    color: var(--cui-primary);
  }

  .empty-icon .material-icons {
    font-size: 2rem;
  }

  .empty-state h3 {
    margin: 0;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-lg);
  }

  .empty-state p {
    margin: 0;
    max-width: 62ch;
    font-size: 0.84rem;
    line-height: 1.55;
    text-wrap: pretty;
  }

  .empty-capabilities {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--cui-space-xs);
  }

  .empty-capabilities > span {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.35rem 0.65rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
    font: 700 0.68rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.04em;
  }

  .empty-capabilities .material-icons {
    color: var(--cui-primary);
    font-size: 0.95rem;
  }

  .remove-modal-title {
    margin: 0;
    font: 800 0.75rem/1 var(--cui-font-mono);
    letter-spacing: 0.1em;
    color: var(--cui-text-primary);
  }

  .remove-modal-copy {
    margin: 0 0 var(--cui-space-md);
    color: var(--cui-text-secondary);
    font-size: 0.85rem;
    line-height: 1.5;
  }

  .remove-modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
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

  @media (prefers-reduced-motion: reduce) {
    .account-row-card {
      transition: none;
    }
    .account-row-card:hover {
      transform: none;
    }
  }

  @media (max-width: 960px) {
    .account-main-grid {
      grid-template-columns: 48px minmax(0, 1fr) auto;
      grid-template-areas:
        'provider identity actions'
        'plan plan expiry';
    }
    .account-provider {
      grid-area: provider;
    }
    .account-identity {
      grid-area: identity;
    }
    .account-actions {
      grid-area: actions;
    }
    .account-plan-detail {
      grid-area: plan;
    }
    .account-expiry-detail {
      grid-area: expiry;
    }
  }

  @media (max-width: 600px) {
    .engine-banner,
    .account-row-card {
      padding: var(--cui-space-md);
    }
    .account-main-grid {
      grid-template-columns: 44px minmax(0, 1fr);
      grid-template-areas:
        'provider identity'
        'plan expiry'
        'actions actions';
      gap: var(--cui-space-sm);
    }
    .account-actions {
      justify-self: start;
    }
  }
</style>
