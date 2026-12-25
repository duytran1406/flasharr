<!-- Lucian UX/UI Prompt #038 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#038 -->
<script lang="ts">
  import { CircleAlert, CircleCheck, CircleHelp, RefreshCw, TriangleAlert } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import { get } from '$lib/api/client';
  import { realtime } from '$lib/api/socket';
  import { realtimeConnectionIndicator } from '$lib/stores/system';
  import type { EventItem } from '$lib/api/generated/EventItem';
  import type { HealthResponse } from '$lib/api/generated/HealthResponse';
  import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';

  let { showDetails = false }: { showDetails?: boolean } = $props();
  const panelId = $props.id();
  let health = $state<HealthResponse | null>(null);
  let providers = $state<ProviderStatusDto[] | null>(null);
  let checking = $state(true);
  let timedOut = $state(false);
  let request: AbortController | null = null;

  const ws = $derived($realtimeConnectionIndicator);
  const enabled = $derived(providers?.filter((provider) => provider.enabled));
  const overall = $derived.by(() => {
    if (checking || !health?.status) return 'unknown';
    if (health.status !== 'ok') return 'unhealthy';
    if (ws.status !== 'open' || enabled?.some((p) => p.last_check?.healthy === false))
      return 'degraded';
    if (!enabled || enabled.some((p) => !p.last_check)) return 'unknown';
    return 'healthy';
  });
  const icons = {
    healthy: CircleCheck,
    unhealthy: CircleAlert,
    degraded: TriangleAlert,
    unknown: CircleHelp,
  };
  const StatusIcon = $derived(icons[overall]);
  const summary = $derived(checking ? 'Checking…' : overall);

  async function fetchHealthStatus() {
    request?.abort();
    const current = new AbortController();
    request = current;
    checking = true;
    timedOut = false;
    const timeout = setTimeout(() => current.abort(), 8000);
    try {
      const [result, instances] = await Promise.all([
        get<HealthResponse>('/api/health', { signal: current.signal }).catch(() => null),
        get<ProviderStatusDto[]>('/api/providers/status', { signal: current.signal }).catch(
          () => null,
        ),
      ]);
      if (current !== request) return;
      timedOut = current.signal.aborted;
      health = result;
      providers = Array.isArray(instances) ? instances : null;
    } finally {
      clearTimeout(timeout);
      if (current === request) {
        checking = false;
        request = null;
      }
    }
  }

  function handleManualRefresh() {
    if (!checking) void fetchHealthStatus();
  }

  function applyProviderRealtimeEvents(items: EventItem[]) {
    for (const { event } of items) {
      if (event.kind !== 'provider_status_changed') continue;
      const provider = providers?.find((p) => p.instance_id === event.instance);
      if (!provider) {
        void fetchHealthStatus();
        return;
      }
      provider.last_check = { healthy: event.healthy, message: event.message, latency_ms: null };
      provider.checked_at = Date.now();
    }
  }

  onMount(() => {
    void fetchHealthStatus();
    const socket = realtime();
    const stopProvider = socket.subscribe('provider', {
      onEvents: applyProviderRealtimeEvents,
      onResync: fetchHealthStatus,
    });
    const stopSettings = socket.subscribe('settings', {
      onEvents: (items) => {
        if (
          items.some(
            ({ event }) =>
              event.kind === 'settings_changed' && event.section === 'plugin_instances',
          )
        ) {
          void fetchHealthStatus();
        }
      },
      onResync: fetchHealthStatus,
    });
    return () => {
      stopProvider();
      stopSettings();
      request?.abort();
      request = null;
    };
  });
</script>

{#if !showDetails}
  <button
    type="button"
    class="status-checker-compact cui-icon-button"
    popovertarget={panelId}
    aria-label={`System health status: ${summary}`}
    title={`System health: ${summary}`}
  >
    <span class="status-dot-health" data-state={overall}
      ><StatusIcon size={18} aria-hidden="true" /></span
    >
  </button>
{/if}

<section
  id={panelId}
  popover={showDetails ? undefined : 'auto'}
  class="ux u038"
  class:status-tooltip={!showDetails}
  class:status-checker-detailed={showDetails}
  aria-label="System health"
>
  <div class="tooltip-header">
    <strong>System health</strong>
    <span role="status" data-state={overall}>{summary}</span>
    <button
      type="button"
      class="cui-icon-button refresh-btn"
      onclick={handleManualRefresh}
      aria-disabled={checking}
      aria-label="Refresh system health"
      title="Refresh system health"
    >
      <RefreshCw size={18} aria-hidden="true" />
    </button>
  </div>
  {#if !checking && (!health?.status || !providers)}
    <p role="alert">
      {timedOut ? 'Health check timed out.' : 'Some checks are unavailable.'} Use Refresh to retry.
    </p>
  {/if}
  <dl>
    <div class="service-row">
      <dt>Server</dt>
      <dd>{checking ? 'Checking…' : health?.status || 'Unknown'}</dd>
    </div>
    <div class="service-row">
      <dt>WebSocket</dt>
      <dd>{ws.text}</dd>
    </div>
    {#each providers ?? [] as provider (provider.instance_id)}
      {@const probe = provider.last_check}
      <div class="service-row">
        <dt>{provider.name || provider.plugin}</dt>
        <dd>
          {#if !provider.enabled}Disabled{:else if checking}Checking…{:else if !probe}Unknown{:else}
            <span data-state={probe.healthy ? 'healthy' : 'unhealthy'}
              >{probe.healthy ? 'Healthy' : 'Unhealthy'}</span
            >
            {#if probe.latency_ms != null}<span class="latency">{probe.latency_ms} ms</span>{/if}
          {/if}
        </dd>
        {#if !checking && provider.enabled && probe?.message}<dd class="message">
            {probe.message}
          </dd>{/if}
      </div>
    {/each}
  </dl>
</section>

<style>
  .status-dot-health {
    display: inline-flex;
  }
  [data-state='healthy'] {
    color: var(--cui-success);
  }
  [data-state='unhealthy'] {
    color: var(--cui-danger);
  }
  [data-state='degraded'],
  [role='alert'] {
    color: var(--cui-warning);
  }
  [data-state='unknown'] {
    color: var(--cui-text-tertiary);
  }
  .status-tooltip {
    position: fixed;
    inset: calc(var(--cui-header-height) + var(--cui-space-xs)) var(--cui-screen-margin) auto auto;
    margin: 0;
    padding: 0;
    width: min(380px, 100vw - 2 * var(--cui-screen-margin));
    max-height: calc(100dvh - var(--cui-header-height) - var(--cui-space-lg));
    overflow: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    background: var(--cui-glass-heavy);
    color: var(--cui-text-primary);
    border: 1px solid var(--cui-glass-border);
    border-top-color: var(--cui-glass-border-active);
    border-radius: var(--cui-radius-card);
    box-shadow: var(--cui-shadow-glass);
    transform-origin: 35% top;
  }
  @media (prefers-reduced-motion: no-preference) {
    .u038.status-tooltip {
      opacity: 0;
      transform: scale(0.85);
      transition:
        opacity 0.15s var(--ux-ease),
        transform 0.35s var(--ux-spring),
        display 0.35s allow-discrete,
        overlay 0.35s allow-discrete;
    }
    .u038.status-tooltip:popover-open {
      transform: none;
      opacity: 1;
      transition-duration: 0.15s, 0.4s, 0.4s, 0.4s;
    }
    @starting-style {
      .u038.status-tooltip:popover-open {
        opacity: 0;
        transform: scale(0.85);
      }
    }
  }
  .tooltip-header,
  .service-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    font-size: var(--cui-text-sm);
  }
  .tooltip-header {
    padding-block: var(--cui-space-xxs);
    background: var(--cui-surface-focus);
  }
  strong,
  dt {
    flex: 1;
  }
  .service-row {
    border-block-start: 1px solid var(--cui-line);
    flex-wrap: wrap;
    overflow-wrap: anywhere;
  }
  p {
    margin: var(--cui-space-sm) var(--cui-space-md);
    font-size: var(--cui-text-sm);
  }
  dl,
  dd {
    margin: 0;
  }
  dd {
    color: var(--cui-text-secondary);
  }
  .message {
    flex-basis: 100%;
    font-size: var(--cui-text-xs);
  }
  .latency {
    font: var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    margin-inline-start: var(--cui-space-xs);
  }
</style>
