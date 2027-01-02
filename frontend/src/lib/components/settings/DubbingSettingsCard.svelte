<!-- Lucian UX/UI Prompt #244 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#244 -->
<!-- Lucian UX/UI Prompt #008 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#008 -->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import {
    AudioLines,
    Check,
    CheckCircle2,
    Copy,
    KeyRound,
    Network,
    Save,
    ShieldCheck,
    SlidersHorizontal,
    Trash2,
    X,
  } from 'lucide-svelte';
  import { Badge, Button, Modal, Switch } from '@media-set/core-ui';
  import { copyToClipboard } from '$lib/utils/clipboard';
  import DubbingRuntimeSettingsModal from '$lib/components/dubbing/DubbingRuntimeSettingsModal.svelte';
  import FormErrorSummary from '$lib/components/ui/FormErrorSummary.svelte';
  import {
    prefersReducedMotion,
    scrollAndFocusField,
    triggerShakeFields,
    type ValidationSummaryItem,
  } from '$lib/components/ui/formValidation';
  import {
    fetchDubbingHealth,
    fetchDubbingSettings,
    saveDubbingSettings,
    type DubbingHealthResponse,
  } from '$lib/api/dubbing';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    onSaved?: () => void;
  }

  let { onSaved }: Props = $props();

  let loading = $state(true);
  let saving = $state(false);
  let testing = $state(false);
  let error = $state('');
  let showConfigModal = $state(false);
  let showRuntimeModal = $state(false);

  let enabled = $state(false);
  let url = $state('http://192.168.1.200:8787');
  let autoDubEnabled = $state(false);
  let dubarrAutoSubtitleFallback = $state(false);

  let apiKeySet = $state(false);
  let apiKeyInput = $state('');
  let clearApiKey = $state(false);

  let health = $state<DubbingHealthResponse | null>(null);
  let healthError = $state('');
  let copiedEndpoint = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;
  let tried = $state(false);
  let fieldErrors = $state<Record<string, string>>({});
  let summaryKeys = $state<string[]>([]);
  let shakingKeys = $state<string[]>([]);
  let stopShake = () => {};
  let focusTimer: ReturnType<typeof setTimeout> | null = null;

  const FIELD_IDS: Record<string, string> = {
    url: 'dubbing-url',
    api_key: 'dubbing-api-key',
  };

  const FIELD_LABELS: Record<string, string> = {
    url: 'Dubarr URL',
    api_key: 'API Key',
  };

  function validateDubbingForm(): Record<string, string> {
    const errs: Record<string, string> = {};
    const trimmedUrl = url.trim();
    if (!trimmedUrl) {
      errs.url = 'Enter the Dubarr V2 server URL.';
    } else if (!/^https?:\/\/\S+$/i.test(trimmedUrl)) {
      errs.url = 'URL must start with http:// or https://.';
    }
    if (enabled && (!apiKeySet || clearApiKey) && !apiKeyInput.trim()) {
      errs.api_key = 'Enter DUBBING_API_KEY before enabling Dubarr V2.';
    }
    return errs;
  }

  function applyValidation(errs: Record<string, string>) {
    tried = true;
    fieldErrors = errs;
    const keys = Object.keys(errs);
    summaryKeys = [...new Set([...summaryKeys, ...keys])];
    stopShake();
    stopShake = triggerShakeFields(keys, (next) => (shakingKeys = next));
    if (focusTimer) clearTimeout(focusTimer);
    if (keys.length > 0) {
      const firstId = FIELD_IDS[keys[0]!] ?? 'dubbing-url';
      focusTimer = setTimeout(
        () => {
          focusTimer = null;
          scrollAndFocusField(firstId);
        },
        prefersReducedMotion() ? 0 : 200,
      );
    }
  }

  function revalidate() {
    if (!tried) return;
    fieldErrors = validateDubbingForm();
  }

  const summaryItems = $derived<ValidationSummaryItem[]>(
    summaryKeys.map((key) => ({
      key,
      fieldId: FIELD_IDS[key] ?? 'dubbing-url',
      label: FIELD_LABELS[key] ?? key,
      message: fieldErrors[key] ?? '',
      fixed: !fieldErrors[key],
    })),
  );

  onDestroy(() => {
    stopShake();
    if (focusTimer) clearTimeout(focusTimer);
    if (copyTimer) clearTimeout(copyTimer);
  });

  async function handleCopyEndpoint() {
    const ok = await copyToClipboard(url.trim() || displayHost);
    if (!ok) {
      toasts.error('Clipboard unavailable.');
      return;
    }
    copiedEndpoint = true;
    if (copyTimer) clearTimeout(copyTimer);
    copyTimer = setTimeout(() => {
      copiedEndpoint = false;
      copyTimer = null;
    }, 1800);
    toasts.success('Dubarr endpoint copied.');
  }

  const displayHost = $derived.by(() => {
    const raw = url.trim();
    if (!raw) return 'Not set';
    return raw.replace(/^https?:\/\//i, '').replace(/\/+$/, '');
  });

  const badgeTone = $derived<'success' | 'warning' | 'neutral'>(
    enabled && apiKeySet ? 'success' : enabled ? 'warning' : 'neutral',
  );

  const badgeLabel = $derived(
    enabled && apiKeySet ? 'Enabled' : enabled ? 'API Key Missing' : 'Disabled',
  );

  async function loadConfig() {
    loading = true;
    error = '';
    try {
      const cfg = await fetchDubbingSettings();
      enabled = cfg.enabled;
      url = cfg.url;
      autoDubEnabled = cfg.auto_dub_enabled;
      dubarrAutoSubtitleFallback = Boolean(cfg.dubarr_auto_subtitle_fallback);
      apiKeySet = cfg.api_key_set;
      apiKeyInput = '';
      clearApiKey = false;
    } catch (err) {
      error = err instanceof Error ? err.message : 'Unable to load Dubarr V2 configuration.';
    } finally {
      loading = false;
    }
  }

  async function handleSave() {
    const errs = validateDubbingForm();
    if (Object.keys(errs).length > 0) {
      applyValidation(errs);
      return;
    }
    saving = true;
    error = '';
    fieldErrors = {};
    summaryKeys = [];
    try {
      const req = {
        enabled,
        url: url.trim(),
        auto_dub_enabled: autoDubEnabled,
        dubarr_auto_subtitle_fallback: dubarrAutoSubtitleFallback,
        ...(clearApiKey
          ? { api_key: '' }
          : apiKeyInput.trim()
            ? { api_key: apiKeyInput.trim() }
            : {}),
      };
      const saved = await saveDubbingSettings(req);
      enabled = saved.enabled;
      url = saved.url;
      autoDubEnabled = saved.auto_dub_enabled;
      dubarrAutoSubtitleFallback = Boolean(saved.dubarr_auto_subtitle_fallback);
      apiKeySet = saved.api_key_set;
      apiKeyInput = '';
      clearApiKey = false;
      await capabilities.load().catch(() => {});
      toasts.success('Dubarr V2 connection settings saved.');
      showConfigModal = false;
      onSaved?.();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to save Dubarr V2 configuration.';
      toasts.error(error);
    } finally {
      saving = false;
    }
  }

  async function handleTest() {
    testing = true;
    healthError = '';
    health = null;
    try {
      const res = await fetchDubbingHealth();
      health = res;
      toasts.success('Connected to Dubarr V2.');
    } catch (err) {
      healthError = err instanceof Error ? err.message : 'Dubarr V2 connection test failed.';
      toasts.error(healthError);
    } finally {
      testing = false;
    }
  }

  onMount(() => {
    void loadConfig();
  });

  function formatHealthValue(val: unknown): string {
    if (val === null || val === undefined) return '—';
    if (typeof val === 'string' || typeof val === 'number' || typeof val === 'boolean') {
      return String(val);
    }
    if (typeof val === 'object' && 'name' in val && val.name) {
      return String(val.name);
    }
    return JSON.stringify(val);
  }
</script>

<article class="bento-card dubbing-tile" aria-labelledby="dubbing-settings-heading">
  <header class="dubbing-tile-head">
    <div class="tile-main">
      <span class="tile-icon-box" aria-hidden="true">
        <AudioLines size={18} aria-hidden="true" />
      </span>
      <div class="tile-copy">
        <h3 id="dubbing-settings-heading">Dubarr V2 · Vietnamese Dubbing</h3>
        <p class="tile-sub">
          Server-proxied AI voice dubbing and automatic subtitle fallback for imported media.
        </p>
      </div>
    </div>
    <Badge tone={badgeTone} size="xs" dot={enabled}>{badgeLabel}</Badge>
  </header>

  <div class="dubbing-kpi-grid">
    <div class="dubbing-kpi-cell">
      <div class="dubbing-kpi-top">
        <small>Server endpoint</small>
        <button
          type="button"
          class="copy-chip"
          class:is-copied={copiedEndpoint}
          aria-label="Copy Dubarr endpoint"
          onclick={() => void handleCopyEndpoint()}
        >
          {#if copiedEndpoint}
            <Check size={12} aria-hidden="true" /> Copied
          {:else}
            <Copy size={12} aria-hidden="true" /> Copy
          {/if}
        </button>
      </div>
      <b class="mono dubbing-endpoint" title={url}>{displayHost}</b>
      <span class="dubbing-kpi-note">
        {apiKeySet ? 'Encrypted API key stored' : 'API key required to connect'}
      </span>
    </div>

    <div class="dubbing-kpi-cell">
      <small>Auto-dub on import</small>
      <b class:text-ok={autoDubEnabled}>{autoDubEnabled ? 'Enabled' : 'Disabled'}</b>
      <span class="dubbing-kpi-note">
        Automatically queues newly imported movies &amp; episodes for dubbing.
      </span>
    </div>

    <div class="dubbing-kpi-cell">
      <small>Auto-subtitle fallback</small>
      <b class:text-ok={dubarrAutoSubtitleFallback}>
        {dubarrAutoSubtitleFallback ? 'Enabled' : 'Disabled'}
      </b>
      <span class="dubbing-kpi-note">
        Generates missing subtitles via Dubarr when no sidecar is found.
      </span>
    </div>
  </div>

  {#if healthError}
    <p class="ds-callout ds-callout--danger" role="alert">{healthError}</p>
  {:else if health}
    <div class="ds-callout ds-callout--success" role="status">
      <CheckCircle2 size={15} aria-hidden="true" />
      <span><strong>Status:</strong> {formatHealthValue(health.status ?? 'ok')}</span>
      {#if health.gpu !== undefined}
        <span><strong>GPU:</strong> {formatHealthValue(health.gpu)}</span>
      {/if}
      {#if health.vram !== undefined}
        <span><strong>VRAM:</strong> {formatHealthValue(health.vram)}</span>
      {/if}
    </div>
  {/if}

  <footer class="dubbing-tile-foot">
    <span class="proxy-note">
      <ShieldCheck size={14} aria-hidden="true" />
      Proxied via <code>/api/dubbing/*</code> — keys stay server-side.
    </span>

    <div class="tile-actions">
      <Button
        variant="ghost"
        size="sm"
        loading={testing}
        disabled={loading}
        onclick={() => void handleTest()}
      >
        <Network size={15} aria-hidden="true" /> Test Connection
      </Button>
      <Button
        variant="secondary"
        size="sm"
        disabled={loading}
        onclick={() => {
          error = '';
          fieldErrors = {};
          summaryKeys = [];
          shakingKeys = [];
          tried = false;
          showConfigModal = true;
        }}
      >
        <KeyRound size={15} aria-hidden="true" /> Configure
      </Button>
      {#if enabled && apiKeySet}
        <Button
          variant="secondary"
          size="sm"
          disabled={loading}
          onclick={() => {
            showRuntimeModal = true;
          }}
        >
          <SlidersHorizontal size={15} aria-hidden="true" /> Dubarr Settings
        </Button>
      {/if}
    </div>
  </footer>
</article>

<DubbingRuntimeSettingsModal
  open={showRuntimeModal}
  onClose={() => {
    showRuntimeModal = false;
  }}
  onSaved={() => onSaved?.()}
/>

<Modal
  open={showConfigModal}
  onClose={() => {
    showConfigModal = false;
  }}
  maxWidth="560px"
  accent="var(--cui-primary)"
  ariaLabel="Configure Dubarr V2"
>
  {#snippet header()}
    <div class="modal-title-wrap">
      <span class="modal-icon" aria-hidden="true"><AudioLines size={18} /></span>
      <div>
        <h3 class="modal-title">Dubarr V2 Integration</h3>
        <p class="modal-subtitle">
          All requests are proxied server-side via <code>/api/dubbing/*</code>. API keys are stored
          encrypted and never sent to the browser.
        </p>
      </div>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close Dubarr V2 settings"
      onclick={() => {
        showConfigModal = false;
      }}
    >
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <form
    class="modal-form ux"
    novalidate
    onsubmit={(e) => {
      e.preventDefault();
      void handleSave();
    }}
  >
    <FormErrorSummary items={summaryItems} />

    {#if error}
      <p class="ds-callout ds-callout--danger" role="alert">{error}</p>
    {/if}

    <div class="ds-switch-row">
      <Switch bind:checked={enabled} label="Enable Dubarr V2 integration" />
    </div>

    <label
      class="ds-field u244-fd"
      class:is-bad={Boolean(fieldErrors.url)}
      class:is-good={tried && !fieldErrors.url && url.trim().length > 0}
      class:is-shake={shakingKeys.includes('url')}
      for="dubbing-url"
    >
      <span class="ds-label">Dubarr URL</span>
      <div class="u244-bx">
        <input
          id="dubbing-url"
          class="inset-input"
          type="url"
          bind:value={url}
          placeholder="http://192.168.1.200:8787"
          autocomplete="off"
          aria-invalid={Boolean(fieldErrors.url)}
          aria-describedby={fieldErrors.url ? 'dubbing-err-url' : undefined}
          oninput={revalidate}
        />
        <span class="u244-ok" aria-hidden="true"></span>
      </div>
      <div class="u244-ms">
        <div><span id="dubbing-err-url">{fieldErrors.url ?? ''}</span></div>
      </div>
    </label>

    <label
      class="ds-field u244-fd"
      class:is-bad={Boolean(fieldErrors.api_key)}
      class:is-good={tried &&
        !fieldErrors.api_key &&
        (apiKeyInput.trim().length > 0 || (apiKeySet && !clearApiKey))}
      class:is-shake={shakingKeys.includes('api_key')}
      for="dubbing-api-key"
    >
      <span class="ds-label">
        <KeyRound size={14} aria-hidden="true" />
        API Key (<code>DUBBING_API_KEY</code>)
        {#if apiKeySet}
          <Badge tone="success" size="xs">Configured · Encrypted</Badge>
        {/if}
      </span>
      <div class="ds-secret-row">
        <div class="u244-bx ds-secret-box">
          <input
            id="dubbing-api-key"
            class="inset-input"
            type="password"
            bind:value={apiKeyInput}
            placeholder={apiKeySet ? 'Leave blank to keep existing key' : 'Enter DUBBING_API_KEY'}
            autocomplete="new-password"
            disabled={clearApiKey}
            aria-invalid={Boolean(fieldErrors.api_key)}
            aria-describedby={fieldErrors.api_key ? 'dubbing-err-key' : undefined}
            oninput={revalidate}
          />
          <span class="u244-ok" aria-hidden="true"></span>
        </div>
        {#if apiKeySet}
          <Button
            variant={clearApiKey ? 'danger' : 'ghost'}
            size="sm"
            onclick={() => {
              clearApiKey = !clearApiKey;
              if (clearApiKey) apiKeyInput = '';
              revalidate();
            }}
          >
            <Trash2 size={14} aria-hidden="true" />
            {clearApiKey ? 'Will Clear' : 'Clear'}
          </Button>
        {/if}
      </div>
      <div class="u244-ms">
        <div><span id="dubbing-err-key">{fieldErrors.api_key ?? ''}</span></div>
      </div>
      <small class="ds-help">
        Bearer token for the <code>media-dubbing</code> service (stored encrypted in SQLite).
      </small>
    </label>

    <div class="ds-switch-row">
      <Switch bind:checked={autoDubEnabled} label="Auto-dub newly imported media" />
    </div>

    <div class="ds-switch-row">
      <Switch
        bind:checked={dubarrAutoSubtitleFallback}
        label="Auto-generate missing subtitles via Dubarr on import"
      />
    </div>

    <p class="ds-policy">
      <strong>Pipeline settings live in Dubarr:</strong> Flasharr only stores the connection URL,
      encrypted API key, and auto-dub webhook trigger. Open <strong>Dubarr Settings</strong> to configure
      BYOK providers, TTS models, mix mode, UNKNOWN fallback policy, GPU guardrails, and storage roots.
    </p>

    {#if healthError}
      <p class="ds-callout ds-callout--danger" role="alert">{healthError}</p>
    {:else if health}
      <div class="ds-callout ds-callout--success" role="status">
        <CheckCircle2 size={15} aria-hidden="true" />
        <span><strong>Status:</strong> {formatHealthValue(health.status ?? 'ok')}</span>
        {#if health.gpu !== undefined}
          <span><strong>GPU:</strong> {formatHealthValue(health.gpu)}</span>
        {/if}
        {#if health.vram !== undefined}
          <span><strong>VRAM:</strong> {formatHealthValue(health.vram)}</span>
        {/if}
        {#if health.publisher !== undefined}
          <span><strong>Publisher:</strong> {formatHealthValue(health.publisher)}</span>
        {/if}
      </div>
    {/if}
  </form>

  {#snippet footer()}
    <div class="modal-footer-split">
      <Button
        variant="ghost"
        size="sm"
        loading={testing}
        disabled={loading}
        onclick={() => void handleTest()}
      >
        <Network size={15} aria-hidden="true" /> Test Connection
      </Button>
      <div class="footer-right">
        <Button
          variant="ghost"
          size="sm"
          onclick={() => {
            showConfigModal = false;
          }}
        >
          Cancel
        </Button>
        <Button
          variant="primary"
          size="sm"
          loading={saving}
          disabled={loading}
          onclick={() => void handleSave()}
        >
          <Save size={15} aria-hidden="true" /> Save
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .dubbing-tile {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 22px 24px;
    border-radius: var(--cui-radius-card, 8px);
    clip-path: none;
    border: 1px solid color-mix(in srgb, #9966cc 26%, var(--cui-line));
    background: var(--cui-surface-2);
  }

  .dubbing-tile-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .tile-main {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    min-width: 0;
  }

  .tile-icon-box {
    width: 38px;
    height: 38px;
    border-radius: var(--cui-radius-card, 8px);
    border: 1px solid color-mix(in srgb, #9966cc 34%, var(--cui-line));
    background: color-mix(in srgb, #9966cc 12%, var(--cui-surface-1));
    color: #b78be8;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .tile-copy {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .tile-copy h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 1rem;
    font-weight: 700;
    letter-spacing: -0.015em;
    color: var(--cui-text-primary);
  }

  .tile-sub {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .dubbing-kpi-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }

  .dubbing-kpi-cell {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 14px 16px;
    border-radius: var(--cui-radius-card, 8px);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    min-width: 0;
  }

  .dubbing-kpi-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .dubbing-kpi-cell small {
    color: var(--cui-text-tertiary);
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
  }

  .dubbing-kpi-cell b {
    font-size: 0.9375rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dubbing-kpi-cell b.text-ok {
    color: var(--cui-success);
  }

  .dubbing-endpoint {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.875rem;
  }

  .dubbing-kpi-note {
    font-size: 11px;
    line-height: 1.4;
    color: var(--cui-text-tertiary);
  }

  .copy-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 7px;
    border-radius: var(--cui-radius-badge, 4px);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 600 11px/1.3 var(--cui-font-body);
    cursor: pointer;
    transition:
      color 0.18s var(--cui-ease-out),
      border-color 0.18s var(--cui-ease-out),
      background-color 0.18s var(--cui-ease-out);
  }

  .copy-chip:hover {
    color: var(--cui-text-primary);
    border-color: var(--cui-line-strong);
  }

  .copy-chip.is-copied {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-secondary) 12%, var(--cui-surface-2));
  }

  .dubbing-tile-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
    padding-top: 14px;
    border-top: 1px solid var(--cui-line);
  }

  .proxy-note {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }

  .proxy-note code {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .tile-actions {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    justify-content: flex-end;
    margin-inline-start: auto;
    gap: 8px;
  }

  @media (max-width: 960px) {
    .dubbing-kpi-grid {
      grid-template-columns: 1fr;
    }
  }

  .modal-title-wrap {
    display: flex;
    align-items: flex-start;
    gap: 0.65rem;
    min-width: 0;
  }

  .modal-icon {
    color: var(--cui-primary);
    margin-top: 2px;
    flex-shrink: 0;
  }

  .modal-subtitle code,
  .ds-help code {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .modal-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .ds-switch-row {
    display: flex;
    align-items: center;
  }

  .ds-field {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    min-width: 0;
  }

  .ds-label {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }

  .ds-field .inset-input {
    width: 100%;
    min-height: var(--cui-control-height);
  }

  .ds-secret-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .ds-secret-row .inset-input {
    flex: 1;
    min-width: 0;
  }

  .ds-secret-box {
    flex: 1;
    min-width: 0;
  }

  .u244-bx {
    position: relative;
  }

  .u244-bx input {
    width: 100%;
    padding-inline-end: 36px;
  }

  .u244-fd.is-bad input {
    border-color: var(--ux-danger);
    box-shadow: inset 0 0 0 1px var(--ux-danger);
  }

  .u244-fd.is-good input {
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
    position: absolute;
    right: 10px;
    top: 50%;
    margin-top: -9px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--ux-mint);
    transform: scale(0);
    pointer-events: none;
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

  .ds-help {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }

  .ds-policy {
    margin: 0;
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }

  .ds-callout {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.65rem;
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-tag);
    font-size: var(--cui-text-xs);
  }

  .ds-callout--danger {
    border: 1px solid var(--cui-tone-danger-border);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
  }

  .ds-callout--success {
    border: 1px solid var(--cui-tone-success-border);
    background: var(--cui-tone-success-bg);
    color: var(--cui-tone-success-fg);
    font-family: var(--cui-font-mono);
  }

  .ds-callout--success strong {
    color: var(--cui-text-primary);
  }

  .modal-footer-split {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .footer-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
</style>
