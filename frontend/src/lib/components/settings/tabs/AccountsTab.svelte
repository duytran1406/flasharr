<script lang="ts">
  import { KeyRound, Lightbulb, Plus, RefreshCw, Trash2, Wifi, X } from 'lucide-svelte';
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
  import SwitchAccountModal from '$lib/components/accounts/SwitchAccountModal.svelte';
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
    embedded?: boolean;
  }

  let { torboxConfig, torboxAccountProfile, onReload, embedded = false }: Props = $props();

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

<div class="accounts-embed" class:is-embedded={embedded} id="accounts-providers-section">
  <div class="panel-heading account-heading">
    {#if embedded}
      <div class="embed-title-block">
        <h3>Provider Accounts</h3>
        <p>Fshare VIP &amp; TorBox debrid connections.</p>
      </div>
    {:else}
      <p>Gateway to the media universe.</p>
    {/if}
    <div class="panel-actions">
      <Button
        class="account-add-button"
        variant="primary"
        size={embedded ? 'sm' : 'md'}
        onclick={() => (addAccountOpen = true)}
        ><Plus size={16} aria-hidden="true" />Add account</Button
      >
    </div>
  </div>
  <div class="account-list" aria-live="polite">
    {#each rows as account (account.id)}
      <article
        class="status-card-v5 account-row-card"
        class:torbox-account={account.provider === 'torbox'}
        class:inactive={!account.active}
      >
        <Badge
          class="account-status-badge"
          variant={account.active
            ? account.provider === 'torbox'
              ? 'success'
              : 'info'
            : 'default'}>{account.statusLabel}</Badge
        >
        <div class="account-provider">
          <img
            src={account.provider === 'fshare'
              ? '/images/logo_fshare.png'
              : '/images/logo_torbox.png'}
            alt={account.provider === 'fshare' ? 'Fshare' : 'TorBox'}
          />{#if account.provider === 'fshare' && account.active}<span
              class="account-online-dot"
              aria-label="Online"
            ></span>{/if}
        </div>
        <button
          class="account-identity"
          type="button"
          title={`Inspect ${account.email}`}
          onclick={() => openAccountModal(account)}
          ><span class="account-email">{account.email}</span><small
            >{account.provider === 'fshare'
              ? 'Fshare'
              : account.subtitle}{#if account.latencyMs !== null}
              · {account.latencyMs}ms{/if}</small
          ></button
        >
        <div class="account-detail account-plan-detail">
          <span>PLAN</span><b class="account-plan">{account.plan}</b>
        </div>
        <div class="account-detail account-expiry-detail">
          <span>EXPIRES</span><b class="account-expiry" class:warn={account.expiryWarning}
            >{account.expiry}</b
          >
        </div>
        <div class="account-actions">
          <Button
            class="account-icon-action"
            variant="ghost"
            size="sm"
            title={account.provider === 'fshare' ? 'Refresh Fshare' : 'Test TorBox connection'}
            disabled={refreshingAccountId !== null || removingAccount}
            onclick={() => refreshAccount(account)}
            >{#if account.provider === 'fshare'}<RefreshCw
                size={16}
                aria-hidden="true"
              />{:else}<Wifi size={16} aria-hidden="true" />{/if}<span class="sr-only"
              >{account.provider === 'fshare' ? 'Refresh Fshare' : 'Test TorBox connection'}</span
            ></Button
          ><Button
            class="account-icon-action danger"
            variant="danger"
            size="sm"
            title={account.provider === 'fshare' ? 'Delete Fshare' : 'Remove TorBox configuration'}
            disabled={refreshingAccountId !== null || removingAccount}
            onclick={() => {
              openAccountModal(account);
              confirmingRemoval = true;
            }}
            ><Trash2 size={16} aria-hidden="true" /><span class="sr-only"
              >{account.provider === 'fshare'
                ? 'Delete Fshare'
                : 'Remove TorBox configuration'}</span
            ></Button
          >
        </div>
        {#if refreshingAccountId === account.id}<small class="account-action-status" role="status"
            >Checking…</small
          >{:else if accountActionResult?.id === account.id}<small
            class="account-action-status"
            role="status">{accountActionResult.message}</small
          >{/if}
      </article>
    {:else}
      <div class="empty-state">
        <KeyRound size={24} aria-hidden="true" />
        <h3>No accounts configured</h3>
        <p>Add an Fshare or TorBox account to unlock provider downloads.</p>
        <Button class="account-add-button" variant="primary" onclick={() => (addAccountOpen = true)}
          ><Plus size={16} aria-hidden="true" />Add account</Button
        >
      </div>
    {/each}
  </div>
  <section class="settings-cluster" aria-labelledby="accounts-bridges-title">
    <header class="cluster-head">
      <h2 id="accounts-bridges-title">Other debrid &amp; stream bridges</h2>
    </header>

    <div class="bento-card bridge-note-card">
      <Lightbulb size={16} aria-hidden="true" />
      <p>
        Using Real-Debrid, AllDebrid, or Premiumize through Stremio resolvers or custom unrestrict
        endpoints? Configure them in
        <a
          href={resolve('/settings?tab=sources' as '/settings')}
          onclick={(event) => jumpToSettingsTab(event, 'sources')}
        >
          Sources → Stremio Addons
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
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if inspectedAccount}
    {@const live = rows.find((r) => r.id === inspectedAccount?.id) ?? inspectedAccount}
    <div class="modal-stack">
      <div class="kv-grid">
        <div class="kv-box">
          <small>Status</small>
          <Badge variant={live.active ? 'success' : 'warning'} size="xs">{live.statusLabel}</Badge>
        </div>
        <div class="kv-box">
          <small>Plan / tier</small>
          <b>{live.plan}</b>
        </div>
        <div class="kv-box">
          <small>Expiry</small>
          <b>{live.expiry}</b>
        </div>
        <div class="kv-box">
          <small>Latency</small>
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
              loading={removingAccount}
              onclick={() => void removeInspectedAccount()}
              ><Trash2 size={16} aria-hidden="true" />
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
              disabled={refreshingAccountId === current.id}
              onclick={() => (confirmingRemoval = true)}
              ><Trash2 size={16} aria-hidden="true" />
              Remove
            </Button>
          {/if}
        </div>

        <div class="footer-right">
          <Button
            size="sm"
            variant="secondary"
            loading={refreshingAccountId === current.id}
            disabled={removingAccount}
            onclick={() => void refreshAccount(current)}
            ><RefreshCw size={16} aria-hidden="true" />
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
  .accounts-embed {
    container: accounts-embed / inline-size;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    gap: 0.75rem;
  }

  .accounts-embed.is-embedded {
    flex: 1;
  }

  .embed-title-block h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-primary);
  }

  .embed-title-block p {
    margin: 2px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .accounts-embed.is-embedded .panel-heading {
    margin-bottom: 0;
  }

  .accounts-embed.is-embedded .account-list {
    max-height: none;
    overflow: visible;
    padding-top: 0.5rem;
  }

  .accounts-embed.is-embedded .account-row-card {
    grid-template-columns: 40px minmax(0, 1.35fr) minmax(68px, 0.52fr) minmax(92px, 0.85fr) auto;
    padding: 0.85rem 1rem;
    min-height: 76px;
  }

  .accounts-embed.is-embedded .account-identity {
    padding-left: 0.75rem;
  }

  .accounts-embed.is-embedded .account-detail {
    padding-left: 0.75rem;
  }

  .accounts-embed.is-embedded .account-detail b {
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }

  .accounts-embed.is-embedded .account-email {
    font-size: 0.875rem;
  }

  .accounts-embed.is-embedded .account-actions :global(.account-icon-action) {
    width: 36px;
    height: 36px;
    min-width: 36px;
  }

  @container accounts-embed (inline-size < 560px) {
    .accounts-embed.is-embedded .account-row-card {
      grid-template-columns: 40px minmax(0, 1fr) auto;
      grid-template-areas:
        'provider identity delete'
        'provider plan expiry';
      gap: 0.5rem 0.75rem;
      min-height: 98px;
    }

    .accounts-embed.is-embedded .account-provider {
      grid-area: provider;
    }

    .accounts-embed.is-embedded .account-identity {
      grid-area: identity;
      padding-left: 0;
      min-height: 36px;
    }

    .accounts-embed.is-embedded .account-plan-detail {
      grid-area: plan;
    }

    .accounts-embed.is-embedded .account-expiry-detail {
      grid-area: expiry;
    }

    .accounts-embed.is-embedded .account-actions {
      grid-area: delete;
    }

    .accounts-embed.is-embedded .account-detail {
      padding-left: 0;
      border-left: 0;
    }
  }

  @media (pointer: coarse) {
    .accounts-embed.is-embedded .account-actions :global(.account-icon-action) {
      width: 44px;
      height: 44px;
      min-width: 44px;
    }
  }

  .accounts-embed.is-embedded .settings-cluster {
    margin-top: auto;
    padding-top: var(--cui-space-sm);
  }

  .panel-heading p {
    color: var(--cui-text-secondary, #91a0ae);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }

  .panel-heading {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 1rem;
  }

  .panel-actions {
    display: flex;
    gap: 0.5rem;
  }

  .account-list {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    max-height: calc(100% - 4.5rem);
    overflow: auto;
    padding-top: 0.75rem;
  }

  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.75rem;
    padding: var(--cui-space-xl) var(--cui-space-md);
    border: 1px dashed var(--cui-line-strong);
    border-radius: 12px;
    background: color-mix(in srgb, var(--cui-surface-1) 80%, transparent);
    text-align: center;
  }

  :global(.account-add-button.flasharr-btn) {
    min-height: 44px;
    padding-inline: 1.15rem;
    font-size: 0.82rem;
    font-weight: 800;
  }

  .account-row-card {
    --account-accent: #ef4444;
    position: relative;
    isolation: isolate;
    display: grid;
    grid-template-columns: 42px calc(40% - 42px) 20% 25% 15%;
    align-items: center;
    column-gap: 0;
    min-height: 86px;
    box-sizing: border-box;
    padding: 1rem 1.25rem;
    border: 1px solid color-mix(in srgb, var(--account-accent) 35%, transparent);
    border-radius: 12px;
    background: linear-gradient(
      110deg,
      color-mix(in srgb, var(--account-accent) 9%, var(--cui-surface-1)),
      var(--cui-surface-1)
    );
    box-shadow: inset 0 1px color-mix(in srgb, var(--cui-text-primary) 5%, transparent);
    overflow: visible;
    transition:
      transform 0.25s cubic-bezier(0.16, 1, 0.3, 1),
      border-color 0.25s,
      box-shadow 0.35s;
  }

  .torbox-account {
    --account-accent: var(--cui-success);
  }

  .account-row-card::before {
    content: '';
    position: absolute;
    z-index: -1;
    inset: 0;
    border-radius: inherit;
    opacity: 0.22;
    background-image: radial-gradient(
      color-mix(in srgb, var(--account-accent) 55%, transparent) 1px,
      transparent 1px
    );
    background-size: 12px 12px;
    mask-image: linear-gradient(90deg, #000, transparent 70%);
    pointer-events: none;
  }

  .account-row-card.inactive {
    opacity: 0.72;
  }

  @media (hover: hover) and (pointer: fine) {
    .account-row-card:hover {
      transform: translateY(-3px);
      border-color: color-mix(in srgb, var(--account-accent) 80%, transparent);
      box-shadow:
        0 8px 32px var(--cui-shadow-color-strong),
        0 0 28px color-mix(in srgb, var(--account-accent) 25%, transparent);
    }
  }

  :global(.account-status-badge) {
    position: absolute;
    top: 0;
    left: 1.25rem;
    transform: translateY(-50%);
    border: 1px solid var(--account-accent) !important;
    background: var(--cui-surface-0) !important;
    color: var(--account-accent) !important;
    font: 700 0.6rem/1 var(--cui-font-mono) !important;
    letter-spacing: 0.08em;
    z-index: 1;
  }

  .account-provider {
    position: relative;
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
  }

  .account-provider img {
    max-width: 36px;
    max-height: 36px;
    object-fit: contain;
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--account-accent) 80%, transparent));
  }

  .account-online-dot {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 9px;
    height: 9px;
    border: 2px solid var(--cui-surface-1);
    border-radius: 50%;
    background: var(--cui-success);
    box-shadow: 0 0 8px var(--cui-success);
  }

  .account-identity {
    border: 0;
    background: none;
    text-align: left;
    cursor: pointer;
    overflow-wrap: anywhere;
    min-height: 44px;
    min-width: 0;
    padding-left: 1rem;
    border-radius: var(--cui-radius-sm);
  }

  .account-identity:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  .account-email {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
    font-size: 1rem;
  }

  .account-identity small,
  .account-detail span {
    display: block;
    color: var(--cui-text-tertiary);
    font: 700 0.625rem/1.4 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.08em;
  }

  .account-detail {
    overflow-wrap: anywhere;
    padding-left: 1rem;
    border-left: 1px solid color-mix(in srgb, var(--account-accent) 22%, transparent);
  }

  .account-detail b {
    display: block;
    margin-top: 0.2rem;
    color: var(--account-accent);
    font-size: 0.9rem;
    font-variant-numeric: tabular-nums;
  }

  .account-actions {
    display: flex;
    gap: 0.35rem;
    justify-self: end;
    align-items: center;
  }

  .account-actions :global(.account-icon-action) {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    min-width: 44px;
    padding: 0;
    border: 1px solid var(--cui-glass-border);
    border-radius: 0.5rem;
  }

  .account-actions :global(.account-icon-action:hover) {
    border-color: var(--account-accent);
    color: var(--account-accent);
  }

  .account-actions :global(.account-icon-action.danger:hover) {
    border-color: var(--cui-danger);
    color: var(--cui-danger);
  }

  .account-actions :global(.account-icon-action:disabled) {
    opacity: 0.55;
    cursor: wait;
  }

  .account-action-status {
    position: absolute;
    right: 1.25rem;
    bottom: 0.25rem;
    color: var(--cui-text-secondary);
    font-size: 0.62rem;
    overflow-wrap: anywhere;
  }

  @media (prefers-reduced-motion: reduce) {
    .account-row-card {
      transition: none;
    }
    .account-row-card:hover {
      transform: none;
    }
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }

  @media (max-width: 900px) {
    .account-row-card {
      grid-template-columns: 42px minmax(0, 1fr) auto;
      grid-template-areas: 'provider identity delete' 'provider plan expiry';
      gap: 0.6rem 1rem;
      min-height: 104px;
    }
    .account-provider {
      grid-area: provider;
    }
    .account-identity {
      grid-area: identity;
    }
    .account-plan-detail {
      grid-area: plan;
    }
    .account-expiry-detail {
      grid-area: expiry;
    }
    .account-actions {
      grid-area: delete;
      align-items: center;
    }
    .account-detail {
      padding-left: 0;
      border-left: 0;
    }
  }

  @media (max-width: 560px) {
    .account-heading {
      align-items: flex-start;
      gap: 0.75rem;
    }
    .panel-actions {
      flex-wrap: wrap;
      justify-content: flex-end;
    }
    .account-row-card {
      grid-template-columns: 40px minmax(0, 1fr) auto;
      min-height: 112px;
      padding: 1rem;
    }
    .account-provider {
      width: 40px;
      height: 40px;
    }
    .account-detail b {
      font-size: 0.72rem;
    }
    :global(.account-status-badge) {
      left: 1rem;
    }
  }

  .account-expiry.warn {
    color: var(--cui-warning);
  }
  @media (max-width: 767px) {
    .account-list {
      max-height: none;
      overflow: visible;
    }
  }
  .settings-cluster {
    margin-top: var(--cui-space-lg);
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
    border-bottom: 1px solid var(--cui-line);
  }

  .cluster-head h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }

  .bridge-note-card {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.7rem 0.95rem;
    border: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-1) 80%, transparent);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .bridge-note-card :global(svg) {
    color: var(--cui-primary);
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
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
  }

  .kv-box small {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }

  .kv-box b {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  .action-status {
    margin: 0;
    padding: 0.5rem 0.7rem;
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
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
</style>
