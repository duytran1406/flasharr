<!-- Lucian UX/UI Prompt #244 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#244 -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Pencil, ExternalLink, Eye, EyeOff, X } from 'lucide-svelte';
  /**
   * Compact Metadata Provider Status Tiles + API Key Modal (`MediaMetadataCard.svelte`).
   * Renders TMDB and TheTVDB as concise clickable tiles and moves detailed explanations
   * and API key testing/saving inside `@media-set/core-ui` `<Modal>`.
   */
  import { Button, Modal } from '@media-set/core-ui';
  import FormErrorSummary from '$lib/components/ui/FormErrorSummary.svelte';
  import {
    prefersReducedMotion,
    scrollAndFocusField,
    triggerShakeFields,
    type ValidationSummaryItem,
  } from '$lib/components/ui/formValidation';
  import { systemStore, type MetadataProvider } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    metadataProviders: MetadataProvider[];
  }

  let { metadataProviders }: Props = $props();

  const METADATA_PROVIDERS = [
    {
      id: 'tmdb',
      name: 'TMDB',
      roleLabel: 'Movies, Posters & Trailers',
      logo: '/images/integrations/tmdb.svg',
      url: 'https://www.themoviedb.org/settings/api',
      whyNeeded:
        'Powers Discover movie & TV posters, cast, ratings, franchise collections, and YouTube trailers.',
    },
    {
      id: 'tvdb',
      name: 'TheTVDB',
      roleLabel: 'Canonical TV Episode Numbering',
      logo: '/images/integrations/tvdb.png',
      url: 'https://thetvdb.com/api-information',
      whyNeeded:
        'Powers canonical TV season & episode numbering for accurate Sonarr-compatible episode matching.',
    },
  ] as const;

  let editingProvider = $state<string | null>(null);
  let providerKeyInput = $state('');
  let showProviderKey = $state(false);
  let providerFeedback = $state('');
  let providerError = $state('');
  let testingProvider = $state(false);
  let savingProvider = $state(false);
  let tried = $state(false);
  let shakingKeys = $state<string[]>([]);
  let keyFieldError = $state('');
  let summaryKeys = $state<string[]>([]);
  let stopShake = () => {};
  let focusTimer: ReturnType<typeof setTimeout> | null = null;

  onDestroy(() => {
    stopShake();
    if (focusTimer) clearTimeout(focusTimer);
  });

  function flagKeyError(message: string) {
    tried = true;
    keyFieldError = message;
    if (!summaryKeys.includes('key')) summaryKeys = ['key'];
    stopShake();
    stopShake = triggerShakeFields(['key'], (next) => (shakingKeys = next));
    if (focusTimer) clearTimeout(focusTimer);
    focusTimer = setTimeout(
      () => {
        focusTimer = null;
        scrollAndFocusField('general-provider-key');
      },
      prefersReducedMotion() ? 0 : 200,
    );
  }

  const summaryItems = $derived<ValidationSummaryItem[]>(
    summaryKeys.map((k) => ({
      key: k,
      fieldId: 'general-provider-key',
      label: `${editingProvider?.toUpperCase() ?? 'Provider'} API key`,
      message: keyFieldError,
      fixed: !keyFieldError,
    })),
  );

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

  function providerMeta(provider: string) {
    return METADATA_PROVIDERS.find((p) => p.id === provider) ?? METADATA_PROVIDERS[0];
  }

  function openProviderEditor(provider: string) {
    editingProvider = provider;
    providerKeyInput = '';
    showProviderKey = false;
    providerFeedback = '';
    providerError = '';
    keyFieldError = '';
    summaryKeys = [];
    shakingKeys = [];
    tried = false;
  }

  function closeProviderEditor() {
    if (savingProvider || testingProvider) return;
    editingProvider = null;
    providerKeyInput = '';
    showProviderKey = false;
    providerFeedback = '';
    providerError = '';
    keyFieldError = '';
    summaryKeys = [];
    shakingKeys = [];
    tried = false;
  }

  async function testProviderKey() {
    if (!editingProvider) return;
    if (!providerKeyInput.trim() && !providerRow(editingProvider).configured) {
      flagKeyError('Enter an API key to test this metadata provider.');
      return;
    }
    testingProvider = true;
    providerFeedback = providerError = keyFieldError = '';
    const result = await systemStore.testMetadataProvider(editingProvider, providerKeyInput);
    testingProvider = false;
    if (result.success) {
      providerFeedback = result.message ?? 'Connection verified.';
      summaryKeys = [];
    } else {
      flagKeyError(result.message ?? 'Connection check failed. Verify the API key and try again.');
    }
  }

  async function saveProviderKey() {
    if (!editingProvider) return;
    if (!providerKeyInput.trim()) {
      flagKeyError('Enter an API key before saving.');
      return;
    }
    savingProvider = true;
    providerFeedback = providerError = keyFieldError = '';
    const result = await systemStore.saveMetadataProvider(editingProvider, providerKeyInput);
    savingProvider = false;
    if (!result.success) {
      flagKeyError(result.message ?? 'Could not save metadata provider key.');
      return;
    }
    toasts.success(result.message ?? 'Metadata provider API key saved.');
    closeProviderEditor();
  }
</script>

<div class="provider-grid">
  {#each METADATA_PROVIDERS as provider (provider.id)}
    {@const row = providerRow(provider.id)}
    <article class="provider-tile">
      <a
        class="provider-logo"
        href={provider.url}
        target="_blank"
        rel="noreferrer external"
        aria-label={`Open ${provider.name}`}><img src={provider.logo} alt={provider.name} /></a
      >
      <div class="provider-copy">
        <div class="provider-name-line">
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
        <span class="provider-role">{provider.roleLabel}</span>
        {#if row.configured && row.maskedKey}
          <code class="provider-key-pill mono">{row.maskedKey}</code>
        {/if}
      </div>
      <Button
        class="metadata-edit"
        size="sm"
        variant="ghost"
        title={`Edit ${provider.name} metadata provider`}
        aria-label={`Configure ${provider.name} metadata API key`}
        onclick={() => openProviderEditor(provider.id)}
        ><Pencil size={16} aria-hidden="true" /></Button
      >
    </article>
  {/each}
</div>
<p class="provider-attribution">
  This product uses the <a href="https://www.themoviedb.org" target="_blank" rel="noreferrer"
    >TMDB API</a
  >
  but is not endorsed or certified by TMDB. Metadata provided by
  <a href="https://thetvdb.com/subscribe" target="_blank" rel="noreferrer">TheTVDB</a>.
</p>

<Modal
  open={!!editingProvider}
  onClose={closeProviderEditor}
  maxWidth="480px"
  accent="var(--cui-gold)"
  ariaLabel="Edit metadata provider API key"
>
  {#snippet header()}
    {@const activeMeta = editingProvider ? providerMeta(editingProvider) : null}
    <div class="modal-head">
      <div>
        <p class="modal-title">Edit {editingProvider?.toUpperCase()} API key</p>
        <p class="modal-sub">
          {activeMeta
            ? activeMeta.whyNeeded
            : 'Test before saving. Saved credentials apply live without restart.'}
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close metadata key dialog"
        disabled={savingProvider || testingProvider}
        onclick={closeProviderEditor}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <form
    id="metadata-key-form"
    class="modal-form ux"
    novalidate
    onsubmit={(event) => {
      event.preventDefault();
      void saveProviderKey();
    }}
  >
    <FormErrorSummary items={summaryItems} />

    <p class="field-label">
      <span>Current key</span>
      <span class="mono">
        {editingProvider ? providerRow(editingProvider).maskedKey || 'Not configured' : ''}
      </span>
    </p>

    <div
      class="u244-fd"
      class:is-bad={Boolean(keyFieldError)}
      class:is-good={tried && !keyFieldError && providerKeyInput.trim().length > 0}
      class:is-shake={shakingKeys.includes('key')}
    >
      <label class="field-label" for="general-provider-key">New API key</label>
      <div class="key-input-wrap u244-bx">
        <input
          id="general-provider-key"
          class="mono-key-input"
          type={showProviderKey ? 'text' : 'password'}
          bind:value={providerKeyInput}
          placeholder="e.g. a1b2c3d4e5f6g7h8i9j0..."
          autocomplete="off"
          spellcheck="false"
          aria-invalid={Boolean(keyFieldError)}
          aria-describedby={keyFieldError ? 'metadata-key-error' : undefined}
          oninput={() => {
            if (tried && providerKeyInput.trim()) {
              keyFieldError = '';
            }
          }}
        />
        <span class="u244-ok" aria-hidden="true"></span>
        <button
          type="button"
          aria-label={showProviderKey ? 'Hide API key' : 'Reveal API key'}
          onclick={() => (showProviderKey = !showProviderKey)}
        >
          {#if showProviderKey}<EyeOff size={16} aria-hidden="true" />{:else}<Eye
              size={16}
              aria-hidden="true"
            />{/if}
        </button>
      </div>
      <div class="u244-ms">
        <div><span id="metadata-key-error">{keyFieldError}</span></div>
      </div>
    </div>

    {#if editingProvider}
      <p class="key-portal-hint">
        Need a key? Open
        <a href={providerMeta(editingProvider).url} target="_blank" rel="noreferrer external">
          {providerMeta(editingProvider).name} API settings <ExternalLink
            size={14}
            aria-hidden="true"
          />
        </a>
      </p>
    {/if}

    {#if providerError}
      <p class="form-error" role="alert">{providerError}</p>
    {:else if providerFeedback}
      <p class="form-feedback" role="status">{providerFeedback}</p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="form-actions">
      <Button
        size="sm"
        variant="secondary"
        loading={testingProvider}
        disabled={savingProvider || testingProvider}
        onclick={testProviderKey}
      >
        Test
      </Button>
      <Button
        size="sm"
        variant="ghost"
        disabled={savingProvider || testingProvider}
        onclick={closeProviderEditor}
      >
        Cancel
      </Button>
      <Button
        size="sm"
        accent="var(--cui-gold)"
        loading={savingProvider}
        disabled={savingProvider || testingProvider}
        onclick={() => void saveProviderKey()}
      >
        Save
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .provider-grid {
    display: flex;
    flex-direction: column;
    gap: 12px;
    flex: 1;
  }

  .provider-tile {
    display: grid;
    grid-template-columns: 56px minmax(0, 1fr) 44px;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
    min-height: 96px;
    padding: 16px;
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: color-mix(in srgb, var(--cui-surface-1) 88%, transparent);
    box-sizing: border-box;
    transition: border-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .provider-tile:hover {
    border-color: var(--cui-line-strong);
  }

  .provider-name-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .provider-role {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.35;
  }

  .provider-key-pill {
    padding: 2px 7px;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    color: var(--cui-primary);
    font-size: var(--cui-text-xs);
  }

  .provider-logo {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    box-sizing: border-box;
    border-radius: var(--cui-radius-sm);
  }

  .provider-logo:focus-visible,
  .provider-attribution a:focus-visible,
  .key-portal-hint a:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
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
  }

  .provider-status {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    color: var(--cui-warning);
    font: 600 var(--cui-text-xs)/1.4 var(--cui-font-body);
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
  }

  :global(.metadata-edit.flasharr-btn) {
    display: grid;
    width: 44px;
    min-width: 44px;
    height: 44px;
    place-items: center;
    padding: 0;
    border-color: color-mix(in srgb, var(--cui-primary) 30%, var(--cui-line));
    color: var(--cui-primary);
  }

  .provider-attribution {
    margin: auto 0 0;
    padding-top: 12px;
    border-top: 1px solid var(--cui-line);
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }

  .provider-attribution a {
    color: var(--cui-primary);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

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
    font: 700 var(--cui-text-lg)/1.25 var(--cui-font-heading);
  }

  .modal-sub {
    margin: 0.25rem 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }

  .modal-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .field-label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    margin: 0;
    color: var(--cui-text-tertiary);
    font: 800 var(--cui-text-xs)/1 var(--cui-font-mono);
  }

  .field-label .mono {
    color: var(--cui-primary);
  }

  .key-input-wrap {
    display: flex;
    align-items: center;
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
  }

  .key-input-wrap:focus-within {
    border-color: var(--cui-input-focus);
  }

  .key-input-wrap:has(input:focus-visible) {
    outline: 2px solid var(--cui-input-focus);
    outline-offset: 2px;
  }

  .key-input-wrap input {
    flex: 1;
    min-width: 0;
    padding: 0.68rem 0.8rem;
    border: 0;
    background: transparent;
    outline: 0;
    color: var(--cui-text-primary);
    font: var(--cui-text-sm) var(--cui-font-mono);
  }

  .key-input-wrap button {
    display: grid;
    place-items: center;
    flex: 0 0 var(--cui-control-height);
    width: var(--cui-control-height);
    height: var(--cui-control-height);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .key-portal-hint {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }

  .key-portal-hint a {
    color: var(--cui-primary);
    text-decoration: none;
  }

  .form-feedback,
  .form-error {
    margin: 0;
    font-size: var(--cui-text-xs);
  }

  .form-feedback {
    color: var(--cui-success);
  }

  .form-error {
    color: var(--cui-danger);
  }

  .u244-fd {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .u244-bx {
    position: relative;
  }

  .u244-fd.is-bad .key-input-wrap {
    border-color: var(--ux-danger);
    box-shadow: inset 0 0 0 1px var(--ux-danger);
  }

  .u244-fd.is-good .key-input-wrap {
    border-color: color-mix(in srgb, var(--ux-mint) 60%, transparent);
  }

  .u244-fd.is-shake .u244-bx {
    animation: u244-sh 0.4s;
  }

  @keyframes u244-sh {
    20%,
    60% {
      transform: translateX(-5px);
    }
    40%,
    80% {
      transform: translateX(5px);
    }
  }

  .u244-ok {
    flex: none;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--ux-mint);
    position: relative;
    transform: scale(0);
    transition: transform 0.35s cubic-bezier(0.3, 1.7, 0.5, 1);
  }

  .u244-ok::after {
    content: '';
    position: absolute;
    left: 6px;
    top: 3px;
    width: 4px;
    height: 8px;
    border: solid var(--ux-accent-ink);
    border-width: 0 2px 2px 0;
    transform: rotate(45deg);
  }

  .u244-fd.is-good .u244-ok {
    transform: none;
  }

  .u244-ms {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.3s cubic-bezier(0.3, 1, 0.4, 1);
  }

  .u244-ms > div {
    min-height: 0;
    overflow: hidden;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--ux-danger);
  }

  .u244-fd.is-bad .u244-ms {
    grid-template-rows: 1fr;
  }

  @media (prefers-reduced-motion: reduce) {
    .u244-ms,
    .u244-ok {
      transition: none;
    }
    .u244-fd.is-shake .u244-bx {
      animation: none;
    }
  }

  .form-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }
</style>
