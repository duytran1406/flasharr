<script lang="ts">
  import {
    ArrowLeftRight,
    CircleUserRound,
    Download,
    ExternalLink,
    Eye,
    EyeOff,
    Lock,
    Mail,
    TriangleAlert,
    UserCog,
    X,
  } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { accountStore } from '$lib/stores/account.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { Badge } from '@media-set/core-ui';
  import { Modal } from '@media-set/core-ui';
  import { Button } from '@media-set/core-ui';

  let { onDismiss = () => {} }: { onDismiss?: () => void } = $props();

  let showSwitchForm = $state(false);
  let newEmail = $state('');
  let newPassword = $state('');
  let switching = $state(false);
  let showPassword = $state(false);

  const account = $derived(accountStore.primary);

  async function handleSwitch() {
    if (!newEmail.trim() || !newPassword.trim()) {
      toasts.error('Please enter both email and password');
      return;
    }
    switching = true;
    try {
      const result = await accountStore.replace(newEmail.trim(), newPassword.trim());
      if (result.success) {
        toasts.success(result.message || 'Account replaced');
        newEmail = '';
        newPassword = '';
        showSwitchForm = false;
        onDismiss();
      } else {
        toasts.error(result.message || 'Failed to replace account - check credentials');
      }
    } catch {
      toasts.error('Something went wrong while switching account');
    } finally {
      switching = false;
    }
  }

  function dismiss() {
    showSwitchForm = false;
    onDismiss();
  }
</script>

<Modal
  open={true}
  onClose={dismiss}
  maxWidth="460px"
  accent="var(--cui-gold)"
  ariaLabel="Account Warning"
>
  {#snippet header()}
    <div class="header-icon">
      <span class="account-icon" aria-hidden="true"><TriangleAlert size="1em" /></span>
    </div>
    <div class="header-text">
      <h2>Account No Longer VIP</h2>
      <p>Downloads are paused until a valid VIP account is connected</p>
    </div>
    <button class="close-btn" onclick={dismiss} aria-label="Dismiss">
      <span class="account-icon" aria-hidden="true"><X size="1em" /></span>
    </button>
  {/snippet}

  <!-- Account info -->
  <div class="account-status-row">
    <span class="acc-icon" aria-hidden="true"><CircleUserRound size="1em" /></span>
    <div class="acc-info">
      <span class="acc-email">{account?.email ?? 'Unknown'}</span>
      <Badge text="{account?.rank ?? 'FREE'} - No download access" variant="danger" size="sm" />
    </div>
    <a href={resolve('/settings')} class="manage-link" onclick={dismiss}>
      <span class="account-icon" aria-hidden="true"><ExternalLink size="1em" /></span>
      Manage
    </a>
  </div>

  <!-- What this means -->
  <ul class="what-list">
    <li>
      <span class="account-icon" aria-hidden="true"><Download size="1em" /></span>New downloads
      cannot be resolved
    </li>
    <li>
      <span class="account-icon" aria-hidden="true"><Lock size="1em" /></span>Fshare VIP
      subscription required for access
    </li>
    <li>
      <span class="account-icon" aria-hidden="true"><ArrowLeftRight size="1em" /></span>Switch to a
      VIP account to resume
    </li>
  </ul>

  <!-- Actions -->
  {#if !showSwitchForm}
    <div class="modal-actions">
      <Button size="md" onclick={() => (showSwitchForm = true)}
        ><ArrowLeftRight size={16} aria-hidden="true" />Switch Account</Button
      >
      <Button variant="ghost" size="md" onclick={dismiss}>Dismiss for now</Button>
    </div>
  {:else}
    <div class="switch-form">
      <p class="form-title">
        <span class="account-icon" aria-hidden="true"><UserCog size="1em" /></span>
        Switch Account
      </p>

      <div class="field-group">
        <label for="warn-email">EMAIL</label>
        <div class="input-box">
          <span class="account-icon" aria-hidden="true"><Mail size="1em" /></span>
          <input
            id="warn-email"
            type="email"
            bind:value={newEmail}
            placeholder="fshare@email.com"
            disabled={switching}
            autocomplete="username"
          />
        </div>
      </div>

      <div class="field-group">
        <label for="warn-pass">PASSWORD</label>
        <div class="input-box">
          <span class="account-icon" aria-hidden="true"><Lock size="1em" /></span>
          <input
            id="warn-pass"
            type={showPassword ? 'text' : 'password'}
            bind:value={newPassword}
            placeholder="••••••••"
            disabled={switching}
            autocomplete="current-password"
          />
          <button
            class="vis-toggle"
            type="button"
            aria-label={showPassword ? 'Hide password' : 'Show password'}
            aria-pressed={showPassword}
            onclick={() => (showPassword = !showPassword)}
          >
            <span class="account-icon" aria-hidden="true"
              >{#if showPassword}<EyeOff size="1em" />{:else}<Eye size="1em" />{/if}</span
            >
          </button>
        </div>
      </div>

      <div class="form-actions">
        <Button
          variant="ghost"
          size="md"
          onclick={() => (showSwitchForm = false)}
          disabled={switching}>Cancel</Button
        >
        <Button
          size="md"
          loading={switching}
          onclick={handleSwitch}
          disabled={switching || !newEmail || !newPassword}
          >{#if !switching}<ArrowLeftRight size={16} aria-hidden="true" />{/if}{switching
            ? 'Switching…'
            : 'Confirm Switch'}</Button
        >
      </div>
    </div>
  {/if}
</Modal>

<style>
  .header-icon {
    width: 44px;
    height: 44px;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-gold) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 28%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .header-icon .account-icon {
    font-size: 1.4rem;
    color: var(--cui-gold);
  }

  .header-text {
    flex: 1;
  }

  .header-text h2 {
    margin: 0 0 0.2rem;
    font-size: 1.05rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    letter-spacing: -0.01em;
  }

  .header-text p {
    margin: 0;
    font-size: 0.78rem;
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .close-btn {
    background: transparent;
    border: none;
    cursor: pointer;
    padding: 0.25rem;
    color: var(--cui-text-tertiary);
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
    flex-shrink: 0;
  }

  .close-btn:hover {
    color: var(--cui-text-primary);
  }

  .close-btn .account-icon {
    font-size: 1.2rem;
  }

  .account-status-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    background: color-mix(in srgb, var(--cui-gold) 6%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 22%, var(--cui-glass-border));
    border-radius: 0;
    padding: 0.75rem 1rem;
    margin-bottom: 1rem;
  }

  .acc-icon {
    font-size: 2rem;
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .acc-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .acc-email {
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .manage-link {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    text-transform: uppercase;
    color: color-mix(in srgb, var(--cui-primary) 80%, var(--cui-text-secondary));
    text-decoration: none;
    letter-spacing: 0.06em;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
    flex-shrink: 0;
  }

  .manage-link:hover {
    color: var(--cui-primary);
  }

  .manage-link .account-icon {
    font-size: 0.9rem;
  }

  .what-list {
    list-style: none;
    padding: 0;
    margin: 0 0 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .what-list li {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    font-size: 0.78rem;
    color: var(--cui-text-secondary);
  }

  .what-list .account-icon {
    font-size: 1rem;
    color: var(--cui-gold);
    flex-shrink: 0;
  }

  .modal-actions {
    display: flex;
    gap: 0.75rem;
  }

  .switch-form {
    border-top: 1px solid var(--cui-glass-border);
    padding-top: 1.1rem;
  }

  .form-title {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-family: var(--cui-font-mono);
    font-size: 0.78rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-primary);
    margin: 0 0 1rem;
  }

  .form-title .account-icon {
    font-size: 1rem;
    color: var(--cui-primary);
  }

  .field-group {
    margin-bottom: 0.75rem;
  }

  .field-group label {
    display: block;
    font-size: 0.68rem;
    font-weight: 700;
    letter-spacing: 0.1em;
    color: var(--cui-text-secondary);
    margin-bottom: 0.35rem;
    font-family: var(--cui-font-mono);
  }

  .input-box {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    padding: 0.6rem 0.85rem;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .input-box:focus-within {
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-focus);
    box-shadow: var(--cui-glow-primary);
  }

  .input-box .account-icon {
    font-size: 1rem;
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .input-box input {
    flex: 1;
    background: transparent;
    border: none;
    outline: none;
    color: var(--cui-text-primary);
    font-size: 0.85rem;
    font-family: var(--cui-font-mono);
  }

  .input-box input::placeholder {
    color: var(--cui-text-disabled);
  }

  .input-box input:disabled {
    opacity: 0.5;
  }

  .vis-toggle {
    background: transparent;
    border: none;
    cursor: pointer;
    padding: 0;
    color: var(--cui-text-tertiary);
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
    flex-shrink: 0;
  }

  .vis-toggle:hover {
    color: var(--cui-text-primary);
  }

  .vis-toggle .account-icon {
    font-size: 1rem;
  }

  .form-actions {
    display: flex;
    gap: 0.75rem;
    margin-top: 1rem;
  }
</style>
