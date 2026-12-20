<script lang="ts">
  /**
   * Settings · VIP & Debrid Accounts Tab (`AccountsTab.svelte`).
   * Authentic Sonarr/Radarr Download Client Tile-Grid + `+` Add Account Tile + Modal Inspector
   * (`Remove` on the left; `Verify / Refresh` and `Close` on the right).
   */
  import { onMount } from 'svelte';
  import { get as getStoreValue } from 'svelte/store';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { get as apiGet, post as apiPost, del as apiDel } from '$lib/api/client';
  import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
  import { accountStore } from '$lib/stores/account.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import type { SettingsTabId } from '$lib/components/settings/settingsTabs';
  import {
    systemStore,
    torboxSettings,
    type TorBoxProfile,
    type TorBoxSettings,
  } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import SwitchAccountModal from '$lib/components/SwitchAccountModal.svelte';
  import { formatProfileDate, type AccountRow } from './settingsShared.svelte';

  interface EnrichedAccountRow extends AccountRow {
    instanceId?: string;
    statusLabel: 'VIP' | 'ACTIVE' | 'INACTIVE';
    expiryWarning: boolean;
    healthy: boolean | null;
    latencyMs: number | null;
    healthMessage: string;
  }

  interface Props {
    torboxConfig: TorBoxSettings | null;
    torboxAccountProfile: TorBoxProfile | null;
    onReload: () => Promise<void>;
  }

  let { torboxConfig, torboxAccountProfile, onReload }: Props = $props();

  let addAccountOpen = $state(false);
  let inspectedAccount = $state<EnrichedAccountRow | null>(null);
  let confirmingRemoval = $state(false);
  let removingAccount = $state(false);
  let refreshingAccountId = $state<string | null>(null);
  let accountActionResult = $state<{ id: string; message: string } | null>(null);

  let pluginInstances = $state<PluginInstanceDto[]>([]);
  let providerStatuses = $state<ProviderStatusDto[]>([]);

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

  function jumpToSettingsTab(event: MouseEvent, targetTab: string) {
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.ctrlKey ||
      event.shiftKey ||
      event.altKey
    ) {
      return;
    }
    const currentHeader = getStoreValue(pageHeader);
    if (currentHeader?.kind === 'tabs' && currentHeader.tabs.some((tab) => tab.id === targetTab)) {
      event.preventDefault();
      currentHeader.onSelect(targetTab as SettingsTabId);
    }
  }

  function parseTorBoxPlan(healthMessage: string, fallbackPlan?: string): string {
    if (fallbackPlan && fallbackPlan !== 'Profile unavailable') return fallbackPlan;
    const match = healthMessage.match(/plan\s+([^\s.]+)/i);
    if (match?.[1]) return `Plan ${match[1]}`;
    return 'Debrid';
  }

  function formatExpiryWithCountdown(rawIso?: string | null): {
    text: string;
    hasDate: boolean;
    expiringSoon: boolean;
  } {
    if (!rawIso) return { text: '', hasDate: false, expiringSoon: false };
    const ts = Date.parse(rawIso);
    if (Number.isNaN(ts)) return { text: '', hasDate: false, expiringSoon: false };
    const formatted = formatProfileDate(rawIso);
    if (formatted === 'Profile unavailable') {
      return { text: '', hasDate: false, expiringSoon: false };
    }
    const daysLeft = Math.ceil((ts - Date.now()) / 86_400_000);
    if (daysLeft < 0) {
      return { text: `${formatted} · Expired`, hasDate: true, expiringSoon: true };
    }
    if (daysLeft === 0) {
      return { text: `${formatted} · Today`, hasDate: true, expiringSoon: true };
    }
    return {
      text: `${formatted} · ${daysLeft}d left`,
      hasDate: true,
      expiringSoon: daysLeft <= 7,
    };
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
      const healthy = status?.last_check ? status.last_check.healthy : null;
      const active = account.is_active && healthy !== false;
      const plan = account.rank || 'VIP';
      const isVip = active && plan.toUpperCase().includes('VIP');

      return {
        id: `fshare:${account.email}`,
        instanceId: inst?.id,
        provider: 'fshare',
        email: account.email,
        plan,
        expiry: account.expiry || '—',
        active,
        statusLabel: !active ? 'INACTIVE' : isVip ? 'VIP' : 'ACTIVE',
        subtitle: 'Fshare VIP (Tier 1 · +45 pts)',
        expiryWarning: false,
        healthy,
        latencyMs: status?.last_check?.latency_ms ?? null,
        healthMessage: status?.last_check?.message ?? 'Session active',
      };
    });

    const torboxExpiryInfo = formatExpiryWithCountdown(torboxAccountProfile?.premium_expires_at);
    const torboxInstances = pluginInstances.filter((item) => item.plugin === 'torbox');
    const torboxFromInstances: EnrichedAccountRow[] = torboxInstances.map((inst) => {
      const status = providerStatuses.find(
        (item) => item.instance_id === inst.id || item.plugin === 'torbox',
      );
      const keySet = inst.secrets.some((secret) => secret.name === 'api_key' && secret.set);
      const healthMsg = status?.last_check?.message || '';
      const healthy = status?.last_check ? status.last_check.healthy : null;
      const active = inst.enabled && keySet && healthy !== false;

      return {
        id: `torbox:${inst.id}`,
        instanceId: inst.id,
        provider: 'torbox',
        email: torboxAccountProfile?.email || inst.name || 'TorBox Account',
        plan: parseTorBoxPlan(healthMsg, torboxAccountProfile?.plan),
        expiry: torboxExpiryInfo.hasDate
          ? torboxExpiryInfo.text
          : keySet
            ? 'API Key Active'
            : 'Key Missing',
        active,
        statusLabel: active ? 'ACTIVE' : 'INACTIVE',
        subtitle: 'TorBox Cached Debrid (Tier 2 · +30 pts)',
        profile: torboxAccountProfile,
        expiryWarning: torboxExpiryInfo.expiringSoon || !keySet,
        healthy,
        latencyMs: status?.last_check?.latency_ms ?? null,
        healthMessage: healthMsg || 'Debrid API key configured',
      };
    });

    const fallbackTorBoxRows: EnrichedAccountRow[] =
      torboxFromInstances.length === 0 && torboxConfig?.enabled && torboxConfig.api_key
        ? [
            {
              id: 'torbox',
              provider: 'torbox',
              email: torboxAccountProfile?.email || 'TorBox Account',
              plan: torboxAccountProfile?.plan || 'Debrid',
              expiry: torboxExpiryInfo.hasDate ? torboxExpiryInfo.text : 'API Key Active',
              active: true,
              statusLabel: 'ACTIVE',
              subtitle: 'TorBox Cached Debrid (Tier 2 · +30 pts)',
              profile: torboxAccountProfile,
              expiryWarning: torboxExpiryInfo.expiringSoon,
              healthy: null,
              latencyMs: null,
              healthMessage: 'TorBox enabled',
            },
          ]
        : [];

    return [...fshareRows, ...torboxFromInstances, ...fallbackTorBoxRows];
  });

  function openAccountModal(account: EnrichedAccountRow) {
    confirmingRemoval = false;
    inspectedAccount = account;
  }

  function closeAccountModal() {
    if (removingAccount) return;
    confirmingRemoval = false;
    inspectedAccount = null;
  }

  async function removeInspectedAccount() {
    const target = inspectedAccount;
    if (!target) return;
    removingAccount = true;
    try {
      let result: { success: boolean; message?: string };
      if (target.provider === 'fshare') {
        result = await accountStore.logout(target.email);
      } else {
        if (target.instanceId) {
          await apiDel(`/api/plugin-instances/${encodeURIComponent(target.instanceId)}`);
        }
        result = await systemStore.clearTorBoxSettings();
      }
      if (result.success) {
        toasts.success(result.message || 'Account removed.');
        inspectedAccount = null;
        confirmingRemoval = false;
        await reloadAll();
      } else {
        toasts.error(result.message || 'Could not remove account.');
      }
    } catch {
      toasts.error('Network error — account could not be removed.');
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
          (result.success ? 'Fshare VIP session verified.' : 'Failed to refresh Fshare.');
      } else if (account.instanceId) {
        const check = await apiPost<HealthCheckDto>(
          `/api/plugin-instances/${encodeURIComponent(account.instanceId)}/test`,
        );
        success = check.healthy;
        message =
          check.message ||
          (check.healthy ? 'TorBox connected.' : 'Failed to test TorBox connection.');
      } else {
        const result = await systemStore.testTorBoxConnection({
          ...getStoreValue(torboxSettings),
          enabled: true,
        });
        success = result.success;
        message =
          result.message ||
          (result.success ? 'TorBox connected.' : 'Failed to test TorBox connection.');
      }

      accountActionResult = { id: account.id, message };
      if (success) toasts.success(message);
      else toasts.error(message);
    } catch (error) {
      const message =
        error instanceof Error
          ? error.message
          : `Network error — ${account.provider} could not be verified.`;
      accountActionResult = { id: account.id, message };
      toasts.error(message);
    } finally {
      refreshingAccountId = null;
      await reloadAll();
    }
  }
</script>

<div class="accounts-clusters">
  <!-- CLUSTER 1: VIP & Cached Debrid Accounts -->
  <section class="settings-cluster" aria-labelledby="accounts-cluster-title">
    <header class="cluster-head">
      <div class="head-left">
        <h2 id="accounts-cluster-title">VIP &amp; Cached Debrid Accounts</h2>
        <Badge variant="primary" size="xs">{rows.length} CONNECTED</Badge>
      </div>
      <span class="cluster-sub">
        Tier 1 Fshare VIP (+45 pts) &amp; Tier 2 TorBox Debrid (+30 pts) — click any tile to inspect
        or test
      </span>
    </header>

    <div class="accounts-tile-grid" role="group" aria-label="Configured VIP and Debrid accounts">
      {#each rows as account (account.id)}
        <button
          type="button"
          class="account-tile"
          class:is-torbox={account.provider === 'torbox'}
          class:is-inactive={!account.active}
          onclick={() => openAccountModal(account)}
        >
          <div class="tile-top">
            <div class="provider-brand">
              <span class="provider-avatar">
                <img
                  src={account.provider === 'fshare'
                    ? '/images/logo_fshare.png'
                    : '/images/logo_torbox.png'}
                  alt=""
                />
              </span>
              <div class="brand-copy">
                <strong class="account-email" title={account.email}>{account.email}</strong>
                <small>{account.provider === 'fshare' ? 'Fshare VIP' : 'TorBox Debrid'}</small>
              </div>
            </div>
            <Badge
              variant={!account.active
                ? 'warning'
                : account.provider === 'torbox'
                  ? 'success'
                  : 'vip'}
              size="xs"
            >
              {account.statusLabel}
            </Badge>
          </div>

          <div class="pill-strip">
            <span class="meta-pill">Plan: <b>{account.plan}</b></span>
            <span class="meta-pill" class:warn={account.expiryWarning}>
              {account.expiry}
            </span>
            {#if account.latencyMs !== null}
              <span class="meta-pill">{account.latencyMs}ms</span>
            {/if}
          </div>
        </button>
      {/each}

      <button
        type="button"
        class="arr-add-tile account-add-button"
        aria-label="Add VIP or Debrid account"
        onclick={() => (addAccountOpen = true)}
      >
        <span class="material-icons add-plus" aria-hidden="true">add</span>
        <strong>Add Account</strong>
        <span class="add-hint">Fshare VIP · TorBox Debrid</span>
      </button>
    </div>
  </section>

  <!-- CLUSTER 2: Multi-Debrid Routing Bridges -->
  <section class="settings-cluster" aria-labelledby="accounts-bridges-title">
    <header class="cluster-head">
      <h2 id="accounts-bridges-title">Other Debrid &amp; Stream Bridges</h2>
    </header>

    <div class="bridge-note-card">
      <span class="material-icons" aria-hidden="true">tips_and_updates</span>
      <p>
        Using Real-Debrid, AllDebrid, or Premiumize through Stremio resolvers or custom unrestrict
        endpoints? Configure them in
        <a
          href={resolve('/settings?tab=sources' as '/settings')}
          onclick={(event) => jumpToSettingsTab(event, 'sources')}
        >
          Sources → Stremio Addons
        </a>
        or
        <a
          href={resolve('/settings?tab=indexers' as '/settings')}
          onclick={(event) => jumpToSettingsTab(event, 'indexers')}
        >
          Indexers → Direct HTTP / Debrid Hosts
        </a>.
      </p>
    </div>
  </section>
</div>

<SwitchAccountModal
  open={addAccountOpen}
  onclose={() => (addAccountOpen = false)}
  onswitched={() => {
    void reloadAll();
  }}
/>

<Modal
  open={inspectedAccount !== null}
  onClose={closeAccountModal}
  maxWidth="520px"
  accent={inspectedAccount?.provider === 'torbox' ? 'var(--cui-secondary)' : 'var(--cui-primary)'}
  ariaLabel={inspectedAccount ? `Manage ${inspectedAccount.email}` : 'Manage Account'}
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <h3>{inspectedAccount?.email ?? 'Account Details'}</h3>
        <p class="modal-sub">{inspectedAccount?.subtitle ?? ''}</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close account dialog"
        disabled={removingAccount}
        onclick={closeAccountModal}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  {#if inspectedAccount}
    {@const live = rows.find((r) => r.id === inspectedAccount?.id) ?? inspectedAccount}
    <div class="modal-stack">
      <div class="kv-grid">
        <div class="kv-box">
          <small>STATUS</small>
          <Badge variant={live.active ? 'success' : 'warning'} size="xs">{live.statusLabel}</Badge>
        </div>
        <div class="kv-box">
          <small>PLAN / TIER</small>
          <b>{live.plan}</b>
        </div>
        <div class="kv-box">
          <small>EXPIRY</small>
          <b>{live.expiry}</b>
        </div>
        <div class="kv-box">
          <small>LATENCY</small>
          <b>{live.latencyMs !== null ? `${live.latencyMs} ms` : '—'}</b>
        </div>
      </div>

      {#if accountActionResult?.id === live.id}
        <p class="action-status" role="status">{accountActionResult.message}</p>
      {:else if live.healthMessage}
        <p class="action-status">{live.healthMessage}</p>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    {#if inspectedAccount}
      {@const current = rows.find((r) => r.id === inspectedAccount?.id) ?? inspectedAccount}
      <div class="arr-modal-footer">
        <div class="footer-left">
          {#if confirmingRemoval}
            <Button
              size="sm"
              variant="danger"
              icon="delete_forever"
              loading={removingAccount}
              onclick={() => void removeInspectedAccount()}
            >
              Confirm Remove
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={removingAccount}
              onclick={() => (confirmingRemoval = false)}
            >
              Keep
            </Button>
          {:else}
            <Button
              size="sm"
              variant="danger"
              icon="delete_outline"
              disabled={refreshingAccountId === current.id}
              onclick={() => (confirmingRemoval = true)}
            >
              Remove
            </Button>
          {/if}
        </div>

        <div class="footer-right">
          <Button
            size="sm"
            variant="secondary"
            icon="sync"
            loading={refreshingAccountId === current.id}
            disabled={removingAccount}
            onclick={() => void refreshAccount(current)}
          >
            {current.provider === 'fshare' ? 'Refresh Session' : 'Test Connection'}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onclick={() => {
              closeAccountModal();
              addAccountOpen = true;
            }}
          >
            Switch / Update
          </Button>
          <Button
            size="sm"
            variant="primary"
            disabled={removingAccount}
            onclick={closeAccountModal}
          >
            Close
          </Button>
        </div>
      </div>
    {/if}
  {/snippet}
</Modal>

<style>
  .accounts-clusters {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
    max-width: 1220px;
    width: 100%;
    margin: 0 auto;
    padding-bottom: var(--cui-space-lg);
  }

  .settings-cluster {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .cluster-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs) var(--cui-space-md);
    padding-bottom: 6px;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .head-left {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .cluster-head h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 1.05rem;
    color: var(--cui-text-primary);
  }

  .cluster-sub {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .accounts-tile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 280px), 1fr));
    gap: var(--cui-space-sm);
  }

  .account-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    align-items: stretch;
    gap: 0.7rem;
    min-height: 128px;
    padding: 0.9rem 1.05rem;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 32%, var(--cui-glass-border));
    background: var(--cui-glass);
    color: inherit;
    text-align: start;
    cursor: pointer;
    min-width: 0;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .account-tile.is-torbox {
    border-color: color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-glass-border));
  }

  .account-tile.is-inactive {
    border-color: var(--cui-glass-border);
    opacity: 0.76;
  }

  .account-tile:hover {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-glass));
  }

  .tile-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .provider-brand {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    min-width: 0;
    flex: 1;
  }

  .provider-avatar {
    width: 38px;
    height: 38px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    padding: 5px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
  }

  .provider-avatar img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }

  .brand-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .account-email {
    font-family: var(--cui-font-heading);
    font-size: 0.94rem;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .brand-copy small {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
  }

  .pill-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .meta-pill {
    padding: 2px 7px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    color: var(--cui-text-secondary);
  }

  .meta-pill b {
    color: var(--cui-text-primary);
  }

  .meta-pill.warn {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 36%, var(--cui-glass-border));
  }

  .arr-add-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 128px;
    padding: var(--cui-space-md);
    border-radius: var(--cui-radius-card, 12px);
    border: 1px dashed color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-surface-2) 55%, transparent);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-add-tile:hover {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
  }

  .add-plus {
    font-size: 1.7rem;
    color: var(--cui-primary);
  }

  .arr-add-tile strong {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .add-hint {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
  }

  .bridge-note-card {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.7rem 0.95rem;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 80%, transparent);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .bridge-note-card .material-icons {
    color: var(--cui-primary);
    font-size: 1.1rem;
    flex-shrink: 0;
  }

  .bridge-note-card p {
    margin: 0;
    line-height: 1.45;
  }

  .bridge-note-card a {
    display: inline-flex;
    align-items: center;
    min-height: 24px;
    color: var(--cui-primary);
    font-weight: 600;
    text-decoration: none;
  }

  .bridge-note-card a:hover {
    text-decoration: underline;
  }

  /* ── Modal ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-head-wrap h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .modal-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .kv-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .kv-box {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .kv-box small {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }

  .kv-box b {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .action-status {
    margin: 0;
    padding: 0.5rem 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .arr-modal-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .footer-left,
  .footer-right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  @media (prefers-reduced-motion: reduce) {
    .account-tile,
    .arr-add-tile {
      transition: none;
    }
  }
</style>
