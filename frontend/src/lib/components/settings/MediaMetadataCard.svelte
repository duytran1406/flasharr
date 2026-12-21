<script lang="ts">
  import { ArrowRight, ExternalLink, Eye, EyeOff, X } from 'lucide-svelte';
  /**
   * Compact Metadata Provider Status Tiles + API Key Modal (`MediaMetadataCard.svelte`).
   * Renders TMDB and TheTVDB as concise clickable tiles and moves detailed explanations
   * and API key testing/saving inside `@media-set/core-ui` `<Modal>`.
   */
  import { Badge, Button, Modal } from '@media-set/core-ui';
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
    if (result.success) providerFeedback = result.message ?? 'Connection verified.';
    else
      providerError =
        result.message ?? 'Connection check failed. Verify the API key and try again.';
  }

  async function saveProviderKey() {
    if (!editingProvider) return;
    if (!providerKeyInput.trim()) {
      providerError = 'Enter an API key before saving.';
      return;
    }
    savingProvider = true;
    providerFeedback = providerError = '';
    const result = await systemStore.saveMetadataProvider(editingProvider, providerKeyInput);
    savingProvider = false;
    if (!result.success) {
      providerError = result.message ?? 'Could not save metadata provider key.';
      return;
    }
    toasts.success(result.message ?? 'Metadata provider API key saved.');
    closeProviderEditor();
  }
</script>

<div class="metadata-tiles-grid" role="group" aria-label="Media metadata providers">
  {#each METADATA_PROVIDERS as provider (provider.id)}
    {@const row = providerRow(provider.id)}
    <button
      type="button"
      class="provider-tile"
      class:connected={row.reachable === true}
      aria-label={`Configure ${provider.name} metadata API key`}
      onclick={() => openProviderEditor(provider.id)}
    >
      <div class="tile-top">
        <span class="provider-logo" aria-hidden="true">
          <img src={provider.logo} alt="" />
        </span>

        <div class="provider-copy">
          <div class="provider-title-row">
            <b>{provider.name}</b>
            {#if row.reachable === true}
              <Badge variant="success" size="xs" noDot={false}>Connected</Badge>
            {:else if row.reachable === false}
              <Badge variant="danger" size="xs" noDot={false}>Unreachable</Badge>
            {:else if row.configured}
              <Badge variant="primary" size="xs" noDot={false}>Configured</Badge>
            {:else}
              <Badge variant="warning" size="xs" noDot={false}>Key Needed</Badge>
            {/if}
          </div>
          <span class="role-sub">{provider.roleLabel}</span>
        </div>
      </div>

      <div class="tile-foot">
        <small class="masked-key mono">
          {row.maskedKey ? `Key: ${row.maskedKey}` : 'No API key saved'}
        </small>
        <span class="edit-cta"
          >{row.configured ? 'Edit Key' : 'Add Key'}
          <ArrowRight size={16} aria-hidden="true" /></span
        >
      </div>
    </button>
  {/each}
</div>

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
        <p class="modal-title">EDIT {editingProvider?.toUpperCase()} API KEY</p>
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
    class="modal-form"
    onsubmit={(event) => {
      event.preventDefault();
      void saveProviderKey();
    }}
  >
    <p class="field-label">
      <span>CURRENT KEY</span>
      <span class="mono">
        {editingProvider ? providerRow(editingProvider).maskedKey || 'Not configured' : ''}
      </span>
    </p>

    <label class="field-label" for="general-provider-key">NEW API KEY</label>
    <div class="key-input-wrap">
      <input
        id="general-provider-key"
        class="mono-key-input"
        type={showProviderKey ? 'text' : 'password'}
        bind:value={providerKeyInput}
        placeholder="e.g. a1b2c3d4e5f6g7h8i9j0..."
        autocomplete="off"
        spellcheck="false"
      />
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
        disabled={savingProvider || testingProvider || !providerKeyInput.trim()}
        onclick={() => void saveProviderKey()}
      >
        Save
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .metadata-tiles-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .provider-tile {
    border-radius: var(--cui-radius-card);
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    align-items: stretch;
    gap: 0.65rem;
    min-height: 118px;
    padding: 0.85rem 1rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: inherit;
    text-align: start;
    cursor: pointer;
    min-width: 0;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .provider-tile.connected {
    border-color: color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
  }

  @media (hover: hover) {
    .provider-tile:hover {
      border-color: color-mix(in srgb, var(--cui-primary) 52%, var(--cui-glass-border));
      background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-1));
    }
  }

  .tile-top {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .provider-logo {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    flex-shrink: 0;
    padding: 5px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
  }

  .provider-logo img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .provider-copy {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    gap: 2px;
  }

  .provider-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }

  .provider-title-row b {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: 0.92rem;
  }

  .role-sub {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tile-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding-top: 0.45rem;
    border-top: 1px solid var(--cui-glass-border);
  }

  .masked-key {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .edit-cta {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    flex-shrink: 0;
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
    font: 800 0.76rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.1em;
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
    letter-spacing: 0.08em;
  }

  .field-label .mono {
    color: var(--cui-primary);
  }

  .key-input-wrap {
    display: flex;
    align-items: center;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
  }

  .key-input-wrap:focus-within {
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 35%, transparent);
  }

  .key-input-wrap input {
    flex: 1;
    min-width: 0;
    padding: 0.68rem 0.8rem;
    border: 0;
    background: transparent;
    outline: 0;
    color: var(--cui-text-primary);
    font: 0.8rem var(--cui-font-mono);
  }

  .key-input-wrap button {
    display: grid;
    place-items: center;
    flex: 0 0 var(--cui-touch-min);
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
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

  .form-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 640px) {
    .metadata-tiles-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .provider-tile {
      transition: none;
    }
  }
</style>
