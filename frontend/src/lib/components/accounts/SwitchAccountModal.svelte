<script lang="ts">
  import {
    ArrowLeftRight,
    Check,
    ChevronDown,
    Eye,
    EyeOff,
    KeyRound,
    Lock,
    Mail,
    Save,
    UserCog,
    X,
  } from 'lucide-svelte';
  import { get } from 'svelte/store';
  import { Button, Modal } from '@media-set/core-ui';
  import { toasts } from '$lib/stores/toasts';
  import { settingsStore } from '$lib/stores/settings';
  import { systemStore, torboxSettings, type TorBoxSettings } from '$lib/stores/system';

  type Provider = 'fshare' | 'torbox';

  interface Props {
    open: boolean;
    onclose: () => void;
    onswitched?: () => void;
  }

  let { open, onclose, onswitched }: Props = $props();

  let provider = $state<Provider>('fshare');
  let pickerOpen = $state(false);

  const PROVIDERS: Record<Provider, { label: string; icon: string }> = {
    fshare: { label: 'Fshare', icon: '/images/logo_fshare.png' },
    torbox: { label: 'TorBox', icon: '/images/logo_torbox.png' },
  };

  let email = $state('');
  let password = $state('');
  let showPassword = $state(false);
  let busy = $state(false);
  let torbox = $state<TorBoxSettings>({
    enabled: true,
    base_url: 'https://api.torbox.app/v1/api',
    api_key: '',
    cache_timeout_secs: 3,
    show_cached_as_source: true,
  });
  let showApiKey = $state(false);

  async function loadTorBox() {
    await systemStore.fetchTorBoxSettings();
    torbox = get(torboxSettings);
  }

  async function submitTorBox(testOnly = false) {
    busy = true;
    try {
      const result = testOnly
        ? await systemStore.testTorBoxConnection({ ...torbox, enabled: true })
        : await systemStore.saveTorBoxSettings({ ...torbox, enabled: true });
      if (result.success)
        toasts.success(result.message || `TorBox ${testOnly ? 'connected' : 'settings saved'}`);
      else
        toasts.error(result.message || `TorBox ${testOnly ? 'connection failed' : 'save failed'}`);
      if (result.success && !testOnly) {
        onswitched?.();
        close();
      }
    } finally {
      busy = false;
    }
  }

  function selectProvider(next: Provider) {
    provider = next;
    pickerOpen = false;
    if (next === 'torbox') loadTorBox();
  }

  function handleTriggerKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      pickerOpen = false;
      return;
    }
    if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(event.key)) {
      event.preventDefault();
      pickerOpen = true;
      queueMicrotask(() => document.getElementById(`provider-option-${provider}`)?.focus());
    }
  }

  function handleOptionKeydown(event: KeyboardEvent, option: Provider) {
    if (event.key === 'Escape') {
      event.preventDefault();
      pickerOpen = false;
      document.getElementById('sw-provider')?.focus();
      return;
    }
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const next: Provider = option === 'fshare' ? 'torbox' : 'fshare';
      provider = next;
      if (next === 'torbox') loadTorBox();
      queueMicrotask(() => document.getElementById(`provider-option-${next}`)?.focus());
    }
  }

  function reset() {
    provider = 'fshare';
    pickerOpen = false;
    email = '';
    password = '';
    torbox = {
      enabled: true,
      base_url: 'https://api.torbox.app/v1/api',
      api_key: '',
      cache_timeout_secs: 3,
      show_cached_as_source: true,
    };
    showPassword = false;
    showApiKey = false;
    busy = false;
  }

  function close() {
    reset();
    onclose();
  }

  async function submit() {
    if (provider === 'torbox') {
      await submitTorBox();
      return;
    }
    if (!email.trim() || !password.trim()) {
      toasts.error('Please enter both email and password');
      return;
    }
    busy = true;
    try {
      const result = await settingsStore.addAccount(email.trim(), password);
      if (result.success) {
        toasts.success(result.message || 'Fshare account added');
        onswitched?.();
        close();
      } else {
        // v2 does not distinguish persisted-but-unverified
        toasts.error(result.message || 'Failed to add Fshare account');
      }
    } catch (error) {
      toasts.error((error as Error)?.message || 'Network error');
    } finally {
      busy = false;
    }
  }
</script>

<div class="switch-account-modal">
  <Modal
    {open}
    onClose={close}
    maxWidth="420px"
    accent="var(--cui-primary)"
    ariaLabel="Add account"
  >
    {#snippet header()}
      <div class="modal-title-row">
        <span class="modal-icon" aria-hidden="true"><UserCog size="1em" /></span>
        <div>
          <h2 id="switch-modal-title" class="modal-title">Add account</h2>
          <p class="modal-sub">Connect an Fshare or TorBox account</p>
        </div>
      </div>
      <button class="close-btn" onclick={close} aria-label="Close"
        ><span class="account-icon" aria-hidden="true"><X size="1em" /></span></button
      >
    {/snippet}

    <div class="field-group">
      <label class="field-label" for="sw-provider">Service</label>
      <div class="provider-picker">
        <button
          id="sw-provider"
          class="provider-trigger"
          type="button"
          aria-haspopup="listbox"
          aria-expanded={pickerOpen}
          aria-controls="provider-options"
          disabled={busy}
          onclick={() => (pickerOpen = !pickerOpen)}
          onkeydown={handleTriggerKeydown}
          ><img src={PROVIDERS[provider].icon} alt="" /><span>{PROVIDERS[provider].label}</span
          ><span class="account-icon" aria-hidden="true"><ChevronDown size="1em" /></span></button
        >
        {#if pickerOpen}
          <div
            id="provider-options"
            class="provider-options"
            role="listbox"
            aria-label="Service provider"
          >
            {#each ['fshare', 'torbox'] as const as option (option)}
              <button
                id={`provider-option-${option}`}
                type="button"
                role="option"
                aria-selected={provider === option}
                onclick={() => selectProvider(option)}
                onkeydown={(event) => handleOptionKeydown(event, option)}
                ><img src={PROVIDERS[option].icon} alt="" /><span>{PROVIDERS[option].label}</span
                >{#if provider === option}<span class="account-icon" aria-hidden="true"
                    ><Check size="1em" /></span
                  >{/if}</button
              >
            {/each}
          </div>
        {/if}
      </div>
    </div>

    <form
      class="provider-body"
      onsubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      {#if provider === 'fshare'}
        <div class="field-group">
          <label class="field-label" for="sw-email">Email</label>
          <div class="input-row">
            <span class="input-icon" aria-hidden="true"><Mail size="1em" /></span><input
              id="sw-email"
              type="email"
              bind:value={email}
              placeholder="your@email.com"
              autocomplete="username"
              disabled={busy}
            />
          </div>
        </div>
        <div class="field-group">
          <label class="field-label" for="sw-password">Password</label>
          <div class="input-row">
            <span class="input-icon" aria-hidden="true"><Lock size="1em" /></span><input
              id="sw-password"
              type={showPassword ? 'text' : 'password'}
              bind:value={password}
              placeholder="••••••••••••"
              autocomplete="current-password"
              disabled={busy}
            /><button
              class="vis-toggle"
              type="button"
              aria-label={showPassword ? 'Hide password' : 'Show password'}
              aria-pressed={showPassword}
              onclick={() => (showPassword = !showPassword)}
              ><span class="account-icon" aria-hidden="true"
                >{#if showPassword}<EyeOff size="1em" />{:else}<Eye size="1em" />{/if}</span
              ></button
            >
          </div>
        </div>
        <Button
          type="submit"
          size="lg"
          loading={busy}
          disabled={busy || !email || !password}
          width="100%"
          >{#if !busy}<ArrowLeftRight size={16} aria-hidden="true" />{/if}{busy
            ? 'Switching…'
            : 'Add Fshare'}</Button
        >
      {:else}
        <div class="field-group">
          <label class="field-label" for="sw-torbox-key">API key</label>
          <div class="input-row">
            <span class="input-icon" aria-hidden="true"><KeyRound size="1em" /></span><input
              id="sw-torbox-key"
              type={showApiKey ? 'text' : 'password'}
              bind:value={torbox.api_key}
              placeholder="TorBox API key"
              autocomplete="off"
              disabled={busy}
            /><button
              class="vis-toggle"
              type="button"
              aria-label={showApiKey ? 'Hide API key' : 'Show API key'}
              aria-pressed={showApiKey}
              onclick={() => (showApiKey = !showApiKey)}
              ><span class="account-icon" aria-hidden="true"
                >{#if showApiKey}<EyeOff size="1em" />{:else}<Eye size="1em" />{/if}</span
              ></button
            >
          </div>
        </div>
        <p class="provider-note">Official API · api.torbox.app</p>
        <div class="torbox-actions">
          <Button
            variant="ghost"
            size="md"
            onclick={() => submitTorBox(true)}
            disabled={busy || !torbox.api_key}>Test</Button
          ><Button size="md" loading={busy} onclick={submit} disabled={busy || !torbox.api_key}
            >{#if !busy}<Save size={16} aria-hidden="true" />{/if}Save TorBox</Button
          >
        </div>
      {/if}
    </form>
  </Modal>
</div>

<style>
  .switch-account-modal :global(.modal-panel) {
    width: min(500px, calc(100vw - 2rem));
    max-height: calc(100dvh - 2rem);
  }

  .switch-account-modal :global(.modal-body) {
    overflow-y: auto;
    padding: 1.75rem 2rem;
  }

  .modal-title-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .modal-icon {
    font-size: var(--cui-text-2xl);
    color: var(--cui-primary);
  }

  .modal-title {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    letter-spacing: -0.01em;
    color: var(--cui-text-primary);
    margin: 0;
  }

  .modal-sub {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    margin: 0.1rem 0 0;
  }

  .close-btn {
    width: var(--cui-control-height);
    height: var(--cui-control-height);
    background: none;
    border: none;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 4px;
    border-radius: var(--cui-radius-control);
    display: flex;
    align-items: center;
    justify-content: center;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .close-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
  }

  .field-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
  }

  .provider-picker {
    position: relative;
  }

  .provider-trigger,
  .provider-options button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 0.65rem;
    border: 1px solid var(--cui-line);
    color: var(--cui-text-primary);
    font: 700 var(--cui-text-xs) var(--cui-font-mono);
    cursor: pointer;
  }

  .provider-trigger {
    min-height: var(--cui-control-height);
    padding: 0.55rem 0.75rem;
    border-radius: var(--cui-radius-control);
    background: var(--cui-input-bg);
    text-align: left;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .provider-trigger:hover {
    border-color: var(--cui-input-focus);
    background: var(--cui-surface-hover);
  }

  .provider-trigger img,
  .provider-options img {
    width: 22px;
    height: 22px;
    object-fit: contain;
  }

  .provider-trigger .account-icon {
    margin-left: auto;
    color: var(--cui-text-tertiary);
  }

  .provider-trigger:focus-visible,
  .provider-options button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .provider-options {
    position: absolute;
    z-index: 2;
    top: calc(100% + 6px);
    left: 0;
    right: 0;
    padding: 0.3rem;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-0);
  }

  .provider-options button {
    min-height: var(--cui-control-height);
    padding: 0.45rem 0.65rem;
    border-color: transparent;
    border-radius: var(--cui-radius-control);
    background: transparent;
    text-align: left;
  }

  .provider-options button:hover,
  .provider-options button[aria-selected='true'] {
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    color: var(--cui-primary);
  }

  .provider-options button .account-icon {
    margin-left: auto;
    color: var(--cui-primary);
    font-size: var(--cui-text-base);
  }

  .input-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-control);
    padding: 0 0.7rem;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .input-row:focus-within {
    border-color: var(--cui-input-focus);
  }

  .input-icon {
    font-size: var(--cui-text-base);
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .input-row input {
    flex: 1;
    background: none;
    border: none;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    padding: 0.62rem 0;
    font-family: var(--cui-font-mono);
  }

  .input-row input::placeholder {
    color: var(--cui-text-disabled);
  }

  .input-row input:disabled {
    opacity: 0.5;
  }

  .provider-body {
    display: flex;
    flex-direction: column;
    gap: 1.15rem;
    padding-top: 1.15rem;
  }

  .provider-note {
    margin: -0.1rem 0 0.2rem;
    color: var(--cui-text-tertiary);
    font: var(--cui-text-xs) var(--cui-font-mono);
  }

  .torbox-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.55rem;
  }

  .vis-toggle {
    width: var(--cui-control-height);
    height: var(--cui-control-height);
    background: none;
    border: none;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 4px;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
    flex-shrink: 0;
  }

  .vis-toggle:hover {
    color: var(--cui-text-primary);
  }

  .vis-toggle .account-icon {
    font-size: var(--cui-text-base);
  }
</style>
