<!-- Lucian UX/UI Prompt #185 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#185 -->
<!-- Lucian UX/UI Prompt #008 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#008 -->
<script lang="ts">
  import { Check, Copy, Eye, EyeOff, RefreshCw, X } from 'lucide-svelte';
  import { onDestroy } from 'svelte';
  import { Button, Modal } from '@media-set/core-ui';

  interface Props {
    open: boolean;
    apiKeySet: boolean;
    rotating: boolean;
    rotatedKey: string;
    errorMessage?: string;
    onClose: () => void;
    onRotate: () => Promise<void> | void;
    onCopy: (key: string) => Promise<boolean> | boolean;
  }

  let {
    open,
    apiKeySet,
    rotating,
    rotatedKey,
    errorMessage = '',
    onClose,
    onRotate,
    onCopy,
  }: Props = $props();

  let revealKey = $state(false);
  let isCopied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  const isRotated = $derived(Boolean(rotatedKey));

  const maskedPreview = $derived.by(() => {
    if (!rotatedKey) return '';
    if (revealKey) return rotatedKey;
    if (rotatedKey.length <= 10) return '••••••••••••';
    return `${rotatedKey.slice(0, 6)}••••••••••••••••${rotatedKey.slice(-4)}`;
  });

  function clearCopyTimer() {
    if (copyTimer !== null) {
      clearTimeout(copyTimer);
      copyTimer = null;
    }
  }

  function handleClose() {
    if (rotating) return;
    clearCopyTimer();
    revealKey = false;
    isCopied = false;
    onClose();
  }

  async function handleCopyClick() {
    if (!rotatedKey) return;
    const ok = await onCopy(rotatedKey);
    if (!ok) return;
    clearCopyTimer();
    isCopied = false;
    queueMicrotask(() => {
      isCopied = true;
      copyTimer = setTimeout(() => {
        isCopied = false;
        copyTimer = null;
      }, 1800);
    });
  }

  $effect(() => {
    if (!open) {
      clearCopyTimer();
      revealKey = false;
      isCopied = false;
    }
  });

  onDestroy(() => {
    clearCopyTimer();
  });
</script>

<Modal
  {open}
  onClose={handleClose}
  maxWidth="540px"
  accent="var(--cui-primary)"
  ariaLabel="Rotate administrator header API key"
>
  {#snippet header()}
    <div class="vault-modal-head">
      <div>
        <p class="modal-title">ADMIN HEADER API KEY VAULT</p>
        <p class="modal-sub">
          Authenticate external scripts via <code>X-Api-Key</code> or
          <code>Authorization: Bearer</code>.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close"
        disabled={rotating}
        onclick={handleClose}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <div class="ux u185" data-state={isRotated ? 'key-phase-rotated' : 'key-phase-initial'}>
    <div class="vault" class:rotated={isRotated}>
      <div class="key old">
        <div class="key-top">
          <small>CURRENT HEADER KEY</small>
          <span class="key-status">
            {isRotated ? 'Revoked immediately' : apiKeySet ? 'In use' : 'Unconfigured'}
          </span>
        </div>
        <b>{apiKeySet ? 'SET · HASHED (SHA-256)' : 'NOT CONFIGURED'}</b>
      </div>

      <div class="key new" aria-hidden={!isRotated}>
        <div class="key-top">
          <small>NEW API KEY (SHOWN ONCE)</small>
          <span class="key-status active">Active now</span>
        </div>

        <div class="ux u008" class:is-copied={isCopied}>
          <div class="u008-box">
            <code class="u008-code" id="rotated-admin-api-key">
              <span class="u008-cmd">{maskedPreview}</span>
            </code>

            <button
              type="button"
              class="reveal-btn"
              aria-label={revealKey ? 'Hide API key' : 'Reveal API key'}
              title={revealKey ? 'Hide API key' : 'Reveal API key'}
              tabindex={isRotated ? 0 : -1}
              onclick={() => (revealKey = !revealKey)}
            >
              {#if revealKey}<EyeOff size={16} aria-hidden="true" />{:else}<Eye
                  size={16}
                  aria-hidden="true"
                />{/if}
            </button>

            <button
              type="button"
              class="u008-btn"
              aria-label="Copy newly rotated admin API key"
              tabindex={isRotated ? 0 : -1}
              onclick={() => void handleCopyClick()}
            >
              <svg class="u008-cp" viewBox="0 0 24 24" aria-hidden="true">
                <rect x="8.5" y="8.5" width="11" height="11" rx="2.5" />
                <path d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2" />
              </svg>
              <svg class="u008-ok" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M5.5 12.5l4.2 4.2L18.5 8" />
              </svg>
            </button>

            <span class="u008-tip" role="status">{isCopied ? 'Copied' : ''}</span>
          </div>
        </div>
      </div>

      {#if isRotated}
        <p class="key-warning" role="status">
          Copy this key now. Flasharr stores only its cryptographic hash and cannot display it
          again. Query-string <code>?apikey=</code> parameters are rejected by M10 security policy.
        </p>
      {:else}
        <p class="vault-copy">
          Rotating generates a fresh cryptographic token and immediately revokes the previous key
          for all header-authenticated clients.
        </p>
      {/if}

      {#if errorMessage}
        <p class="vault-error" role="alert">{errorMessage}</p>
      {/if}

      <div class="vault-actions">
        {#if isRotated}
          <Button variant="secondary" size="sm" onclick={() => void handleCopyClick()}
            >{#if isCopied}<Check size={16} aria-hidden="true" />{:else}<Copy
                size={16}
                aria-hidden="true"
              />{/if}
            {isCopied ? 'Copied' : 'Copy API Key'}
          </Button>
          <Button variant="primary" size="sm" onclick={handleClose}>Done</Button>
        {:else}
          <Button variant="ghost" size="sm" disabled={rotating} onclick={handleClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            size="sm"
            loading={rotating}
            disabled={rotating}
            onclick={() => void onRotate()}
            ><RefreshCw size={16} aria-hidden="true" />
            Rotate &amp; Reveal Key
          </Button>
        {/if}
      </div>
    </div>
  </div>
</Modal>

<style>
  .vault-modal-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    width: 100%;
    flex: 1;
  }

  .modal-title {
    margin: 0;
    font: 800 0.86rem/1.2 var(--cui-font-heading);
    letter-spacing: 0.1em;
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 0.25rem 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }

  .modal-sub code,
  .key-warning code {
    padding: 0.08rem 0.3rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
  }

  .u185 {
    width: 100%;
    max-width: 100%;
    min-width: 0;
    font-variant-numeric: tabular-nums;
  }

  .vault {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .key {
    position: relative;
    padding: 0.85rem 1rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    background: color-mix(in srgb, var(--cui-surface-2) 85%, transparent);
    transition:
      opacity 0.4s var(--cui-ease-standard),
      transform 0.45s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      background 0.4s var(--cui-ease-standard),
      border-color 0.4s var(--cui-ease-standard),
      max-height 0.45s var(--cui-ease-standard),
      padding 0.35s var(--cui-ease-standard),
      margin-top 0.35s var(--cui-ease-standard);
  }

  .key-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .key small {
    font: 700 0.66rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.1em;
    color: var(--cui-text-tertiary);
  }

  .key b {
    display: block;
    margin: 0.45rem 0 0;
    font: 700 0.86rem/1.3 var(--cui-font-mono);
    color: var(--cui-text-primary);
  }

  .key-status {
    font: 700 0.66rem/1.1 var(--cui-font-mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }

  .key-status.active {
    color: var(--cui-primary);
  }

  .key.new {
    max-height: 0;
    opacity: 0;
    overflow: hidden;
    padding: 0 1rem;
    margin-top: 0;
    border-width: 0;
    transform: translateY(-14px);
    pointer-events: none;
  }

  .vault.rotated .key.old {
    opacity: 0.56;
    transform: scale(0.975);
  }

  .vault.rotated .key.new {
    max-height: 190px;
    opacity: 1;
    overflow: visible;
    padding: 0.9rem 1rem;
    border-width: 1px;
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-1));
    transform: none;
    pointer-events: auto;
  }

  /* Lucian #008 copy box + checkmark morph */
  .u008 {
    position: relative;
    width: 100%;
    margin-top: 0.55rem;
  }

  .u008-box {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.35rem;
    width: 100%;
    min-height: 52px;
    padding: 0.25rem 0.35rem 0.25rem 0.8rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    overflow: visible;
    transition:
      border-color 0.35s var(--cui-ease-standard),
      box-shadow 0.45s var(--cui-ease-standard);
  }

  .u008-code {
    position: relative;
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: 600 0.8rem/1.4 var(--cui-font-mono);
    color: var(--cui-text-primary);
    user-select: all;
  }

  .u008-cmd {
    display: inline-block;
  }

  .u008-code::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(
      100deg,
      transparent 20%,
      color-mix(in srgb, var(--cui-secondary) 32%, transparent) 50%,
      transparent 80%
    );
    transform: translateX(-110%);
    pointer-events: none;
  }

  .u008.is-copied .u008-code::after {
    animation: u008-sweep 0.7s var(--cui-ease-standard);
  }

  @keyframes u008-sweep {
    to {
      transform: translateX(110%);
    }
  }

  .reveal-btn,
  .u008-btn {
    position: relative;
    flex: none;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border: 1px solid var(--cui-glass-border);
    padding: 0;
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    display: grid;
    place-items: center;
    cursor: pointer;
    transition:
      background-color 0.3s var(--cui-ease-standard),
      color 0.3s var(--cui-ease-standard),
      border-color 0.3s var(--cui-ease-standard),
      transform 0.4s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .reveal-btn:hover,
  .u008-btn:hover {
    background: var(--cui-surface-3);
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    color: var(--cui-text-primary);
  }

  .reveal-btn:active,
  .u008-btn:active {
    transform: scale(0.9);
  }

  .reveal-btn:focus-visible,
  .u008-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .u008-btn svg {
    position: absolute;
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.9;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition:
      opacity 0.25s var(--cui-ease-standard),
      transform 0.5s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u008-ok {
    opacity: 0;
    transform: scale(0.4) rotate(-30deg);
  }

  .u008-ok path {
    stroke-width: 2.6;
    stroke-dasharray: 22;
    stroke-dashoffset: 22;
    transition: stroke-dashoffset 0.4s var(--cui-ease-standard) 0.08s;
  }

  .u008.is-copied .u008-btn {
    background: var(--cui-secondary);
    border-color: var(--cui-secondary);
    color: var(--cui-surface-0);
  }

  .u008.is-copied .u008-cp {
    opacity: 0;
    transform: scale(0.4) rotate(30deg);
  }

  .u008.is-copied .u008-ok {
    opacity: 1;
    transform: none;
  }

  .u008.is-copied .u008-ok path {
    stroke-dashoffset: 0;
  }

  .u008.is-copied .u008-box {
    border-color: var(--cui-secondary);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--cui-secondary) 16%, transparent);
  }

  .u008-tip {
    position: absolute;
    right: 0;
    top: -40px;
    padding: 5px 10px;
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-secondary);
    color: var(--cui-surface-0);
    font: 800 0.7rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transform: translateY(8px) scale(0.82);
    transform-origin: 80% 100%;
    transition:
      opacity 0.25s var(--cui-ease-standard),
      transform 0.5s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u008.is-copied .u008-tip {
    opacity: 1;
    transform: none;
  }

  .vault-copy {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }

  .key-warning {
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 8%, var(--cui-surface-1));
    color: var(--cui-text-primary);
    font-size: 0.76rem;
    line-height: 1.45;
  }

  .vault-error {
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .vault-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
  }

  @media (prefers-reduced-motion: reduce) {
    .key,
    .u008-box,
    .reveal-btn,
    .u008-btn,
    .u008-btn svg,
    .u008-ok path,
    .u008-tip {
      transition: none;
    }
    .u008.is-copied .u008-code::after {
      animation: none;
    }
  }
</style>
