<script lang="ts">
  import { get } from 'svelte/store';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { accountStore } from '$lib/stores/account.svelte';
  import {
    systemStore,
    torboxSettings,
    type TorBoxProfile,
    type TorBoxSettings,
  } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import SwitchAccountModal from '$lib/components/SwitchAccountModal.svelte';
  import { formatProfileDate, type AccountRow } from './settingsShared.svelte';

  interface Props {
    torboxConfig: TorBoxSettings | null;
    torboxAccountProfile: TorBoxProfile | null;
    onReload: () => Promise<void>;
  }
  let { torboxConfig, torboxAccountProfile, onReload }: Props = $props();

  let addAccountOpen = $state(false);
  let pendingRemoval = $state<AccountRow | null>(null);
  let removingAccount = $state(false);
  let refreshingAccountId = $state<string | null>(null);
  let accountActionResult = $state<{ id: string; message: string } | null>(null);

  function accountRows(): AccountRow[] {
    const fshareRows: AccountRow[] = accountStore.listFormatted.map((account) => ({
      id: `fshare:${account.email}`,
      provider: 'fshare',
      email: account.email,
      plan: account.rank,
      expiry: account.expiry,
      active: account.is_active,
    }));
    const torboxRows: AccountRow[] =
      torboxConfig?.enabled && torboxConfig.api_key
        ? [
            {
              id: 'torbox',
              provider: 'torbox',
              email: torboxAccountProfile?.email || 'Profile unavailable',
              plan: torboxAccountProfile?.plan || 'Profile unavailable',
              expiry: formatProfileDate(torboxAccountProfile?.premium_expires_at),
              active: ['active', 'premium', 'ok', 'subscribed'].includes(
                (torboxAccountProfile?.status || '').toLowerCase(),
              ),
              subtitle: torboxAccountProfile?.status || 'TorBox',
              profile: torboxAccountProfile,
            },
          ]
        : [];
    return [...fshareRows, ...torboxRows];
  }

  async function removeAccount() {
    if (!pendingRemoval) return;
    removingAccount = true;
    try {
      const result =
        pendingRemoval.provider === 'fshare'
          ? await accountStore.logout(pendingRemoval.email)
          : await systemStore.clearTorBoxSettings();
      if (result.success) {
        toasts.success(result.message || 'Account removed');
        pendingRemoval = null;
        await onReload();
      } else {
        toasts.error(result.message || 'Failed to remove account');
      }
    } catch {
      toasts.error('Network error — account could not be removed');
    } finally {
      removingAccount = false;
    }
  }

  async function refreshAccount(account: AccountRow) {
    refreshingAccountId = account.id;
    accountActionResult = null;
    try {
      const result =
        account.provider === 'fshare'
          ? await accountStore.refresh(account.email)
          : await systemStore.testTorBoxConnection({ ...get(torboxSettings), enabled: true });
      const message =
        result.message ||
        (result.success
          ? `${account.provider === 'fshare' ? 'Fshare refreshed' : 'TorBox connected'}`
          : `Failed to ${account.provider === 'fshare' ? 'refresh Fshare' : 'test TorBox connection'}`);
      accountActionResult = { id: account.id, message };
      if (result.success) toasts.success(message);
      else toasts.error(message);
    } catch {
      const message = `Network error — ${account.provider} could not be refreshed`;
      accountActionResult = { id: account.id, message };
      toasts.error(message);
    } finally {
      refreshingAccountId = null;
      await onReload();
    }
  }
</script>

<div class="panel-heading account-heading">
  <p>Gateway to the media universe.</p>
  <div class="panel-actions">
    <Button
      class="account-add-button"
      variant="primary"
      icon="add"
      onclick={() => (addAccountOpen = true)}>Add Account</Button
    >
  </div>
</div>
<div class="account-list" aria-live="polite">
  {#each accountRows() as account (account.id)}
    <article
      class="status-card-v5 account-row-card"
      class:torbox-account={account.provider === 'torbox'}
      class:inactive={!account.active}
    >
      {#if account.active}
        <Badge
          class="account-status-badge"
          variant={account.provider === 'torbox' ? 'success' : 'info'}>ACTIVE</Badge
        >
      {/if}
      <div class="account-provider">
        <img
          src={account.provider === 'fshare'
            ? '/images/logo_fshare.png'
            : '/images/logo_torbox.png'}
          alt={account.provider === 'fshare' ? 'Fshare' : 'TorBox'}
        />{#if account.provider === 'fshare'}<span class="account-online-dot" aria-label="Online"
          ></span>{/if}
      </div>
      <div class="account-identity">
        <div class="account-email">{account.email}</div>
        <small>{account.provider === 'fshare' ? 'Fshare' : account.subtitle}</small>
      </div>
      <div class="account-detail account-plan-detail">
        <span>PLAN</span><b class="account-plan">{account.plan}</b>
      </div>
      <div class="account-detail account-expiry-detail">
        <span>EXPIRES</span><b class="account-expiry">{account.expiry}</b>
      </div>
      <div class="account-actions">
        <Button
          class="account-icon-action"
          variant="ghost"
          size="sm"
          title={account.provider === 'fshare' ? 'Refresh Fshare' : 'Test TorBox connection'}
          disabled={refreshingAccountId === account.id}
          onclick={() => refreshAccount(account)}
          ><span class="material-icons" aria-hidden="true"
            >{refreshingAccountId === account.id
              ? 'sync'
              : account.provider === 'fshare'
                ? 'refresh'
                : 'wifi_tethering'}</span
          ><span class="sr-only"
            >{account.provider === 'fshare' ? 'Refresh Fshare' : 'Test TorBox connection'}</span
          ></Button
        ><Button
          class="account-icon-action danger"
          variant="danger"
          size="sm"
          title={account.provider === 'fshare' ? 'Delete Fshare' : 'Remove TorBox configuration'}
          disabled={refreshingAccountId === account.id}
          onclick={() => (pendingRemoval = account)}
          ><span class="material-icons" aria-hidden="true">delete</span><span class="sr-only"
            >{account.provider === 'fshare' ? 'Delete Fshare' : 'Remove TorBox configuration'}</span
          ></Button
        >{#if refreshingAccountId === account.id}<small class="account-action-status" role="status"
            >Checking…</small
          >{:else if accountActionResult?.id === account.id}<small
            class="account-action-status"
            role="status">{accountActionResult.message}</small
          >{/if}
      </div>
    </article>
  {:else}
    <div class="empty-state">
      <span class="material-icons">key_off</span>
      <h3>No accounts configured</h3>
      <p>Add an Fshare or TorBox account to unlock provider downloads.</p>
      <Button
        class="account-add-button"
        variant="primary"
        icon="add"
        onclick={() => (addAccountOpen = true)}>Add Account</Button
      >
    </div>
  {/each}
</div>

<SwitchAccountModal
  open={addAccountOpen}
  onclose={() => (addAccountOpen = false)}
  onswitched={onReload}
/>

<Modal
  open={!!pendingRemoval}
  onClose={() => !removingAccount && (pendingRemoval = null)}
  maxWidth="380px"
  accent="var(--cui-danger, #ef4444)"
  ariaLabel="Remove account"
>
  {#snippet header()}
    <p class="remove-modal-title">
      REMOVE {pendingRemoval?.provider === 'torbox' ? 'TORBOX' : 'FSHARE'} ACCOUNT
    </p>
  {/snippet}
  <p class="remove-modal-copy">
    {pendingRemoval?.provider === 'torbox'
      ? 'Remove the TorBox configuration? Flasharr will lose TorBox access until configured again.'
      : `Remove ${pendingRemoval?.email}? Flasharr will lose access until this account is added again.`}
  </p>
  <div class="remove-modal-actions">
    <Button
      size="sm"
      variant="ghost"
      disabled={removingAccount}
      onclick={() => (pendingRemoval = null)}>Cancel</Button
    >
    <Button size="sm" variant="danger" loading={removingAccount} onclick={removeAccount}
      >Remove</Button
    >
  </div>
</Modal>

<style>
  .panel-heading {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 1rem;
  }
  .panel-heading p {
    color: var(--cui-text-secondary, #91a0ae);
    font-size: 0.82rem;
    line-height: 1.5;
  }
  .panel-actions {
    display: flex;
    gap: 0.5rem;
  }
  :global(.account-add-button.flasharr-btn) {
    min-height: 44px;
    padding-inline: 1.15rem;
    font-size: 0.82rem;
    font-weight: 800;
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
    text-align: center;
    padding: 5rem 1rem;
    color: var(--cui-text-secondary, #91a0ae);
  }
  .empty-state .material-icons {
    font-size: 2.5rem;
    color: var(--cui-primary, #22d3ee);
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
      color-mix(in srgb, var(--account-accent) 9%, var(--cui-surface-1, #0e151c)),
      var(--cui-surface-1, #0e151c)
    );
    box-shadow: inset 0 1px #ffffff0a;
    overflow: visible;
    transition:
      transform 0.25s cubic-bezier(0.16, 1, 0.3, 1),
      border-color 0.25s,
      box-shadow 0.35s;
  }
  .torbox-account {
    --account-accent: #22c55e;
  }
  .account-row-card:before {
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
  .account-row-card:hover {
    transform: translateY(-3px);
    border-color: color-mix(in srgb, var(--account-accent) 80%, transparent);
    box-shadow:
      0 8px 32px #00000080,
      0 0 28px color-mix(in srgb, var(--account-accent) 25%, transparent);
  }
  :global(.account-status-badge) {
    position: absolute;
    top: 0;
    left: 1.25rem;
    transform: translateY(-50%);
    border: 1px solid var(--account-accent) !important;
    background: var(--cui-surface-0, #0a1016) !important;
    color: var(--account-accent) !important;
    font: 700 0.6rem/1 var(--cui-font-mono, monospace);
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
    border: 2px solid var(--cui-surface-1, #0e151c);
    border-radius: 50%;
    background: var(--cui-success, #22c55e);
    box-shadow: 0 0 8px var(--cui-success, #22c55e);
  }
  .account-identity {
    min-width: 0;
    padding-left: 1rem;
  }
  .account-email {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary, #f4f7fb);
    font-size: 1rem;
  }
  .account-identity small,
  .account-detail span {
    display: block;
    color: var(--cui-text-tertiary, #71808e);
    font: 700 0.6rem/1.4 var(--cui-font-mono, monospace);
    letter-spacing: 0.08em;
  }
  .account-detail {
    padding-left: 1rem;
    border-left: 1px solid color-mix(in srgb, var(--account-accent) 22%, transparent);
  }
  .account-detail b {
    display: block;
    margin-top: 0.2rem;
    color: var(--account-accent);
    font-size: 0.9rem;
  }
  .account-actions {
    display: flex;
    gap: 0.35rem;
    justify-self: end;
  }
  .account-actions :global(.account-icon-action) {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    min-width: 44px;
    padding: 0;
    border: 1px solid var(--cui-glass-border, rgba(255, 255, 255, 0.1));
    border-radius: 0.5rem;
  }
  .account-actions :global(.account-icon-action:hover) {
    border-color: var(--account-accent);
    color: var(--account-accent);
  }
  .account-actions :global(.account-icon-action.danger:hover) {
    border-color: var(--cui-danger, #ef4444);
    color: var(--cui-danger, #ef4444);
  }
  .account-actions :global(.account-icon-action:disabled) {
    opacity: 0.55;
    cursor: wait;
  }
  .account-actions :global(.account-icon-action) :global(.material-icons) {
    font-size: 1rem;
  }
  .account-action-status {
    position: absolute;
    right: 1.25rem;
    bottom: 0.25rem;
    color: var(--cui-text-secondary);
    font-size: 0.62rem;
  }
  .remove-modal-title {
    margin: 0;
    font: 700 0.75rem/1 var(--cui-font-mono, monospace);
    letter-spacing: 0.1em;
    color: #fff;
  }
  .remove-modal-copy {
    margin: 0 0 1.25rem;
    color: var(--cui-text-secondary, #91a0ae);
    font-size: 0.85rem;
    line-height: 1.5;
  }
  .remove-modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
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
</style>
