<script lang="ts">
  import {
    Activity,
    CircleAlert,
    CircleCheck,
    CircleHelp,
    Cloud,
    Database,
    Film,
    Gauge,
    RefreshCw,
    TriangleAlert,
    Tv,
    Webhook,
    Wifi,
  } from 'lucide-svelte';
  import { onMount, onDestroy, untrack } from 'svelte';
  import { animeFade } from '$lib/animations';
  import { Badge } from '@media-set/core-ui';
  import { get } from '$lib/api/client';
  import { realtime } from '$lib/api/socket';
  import { ensureRealtimeStatusSync, realtimeStatus } from '$lib/stores/system';
  import type { EventItem } from '$lib/api/generated/EventItem';
  import type { HealthResponse } from '$lib/api/generated/HealthResponse';
  import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';

  // Health status values serialized by the backend (`HealthStatus`, lowercase)
  type HealthStatus = 'healthy' | 'degraded' | 'unhealthy' | 'unknown' | 'notconfigured';

  interface ServiceHealth {
    status: HealthStatus;
    message: string | null;
    response_time_ms: number | null;
  }

  interface HealthCheckResponse {
    overall_status: HealthStatus;
    websocket: ServiceHealth;
    webhook: ServiceHealth;
    sonarr: ServiceHealth | null;
    radarr: ServiceHealth | null;
    fshare: ServiceHealth;
    fshare_ping: ServiceHealth;
    internet_speed: ServiceHealth;
    database: ServiceHealth;
  }

  interface Props {
    showDetails?: boolean;
  }

  let { showDetails = false }: Props = $props();

  let healthData = $state<HealthCheckResponse | null>(null);
  let isLoading = $state(true);
  let isRefreshing = $state(false);
  let showTooltip = $state(false);
  let livenessOk = $state(true);
  let providersCache = $state<ProviderStatusDto[]>([]);
  let hasLoadedOnce = $state(false);
  let stopSubscriptions: Array<() => void> = [];
  let hideTimeout: ReturnType<typeof setTimeout> | null = null;
  let abortController: AbortController | null = null;

  /**
   * Map one provider's last health check to the legacy ServiceHealth shape.
   * Returns null when no instance is configured for the plugin.
   */
  function mapProvider(statuses: ProviderStatusDto[], plugin: string): ServiceHealth | null {
    const s = statuses.find((x) => x.plugin === plugin);
    if (!s) return null;
    if (!s.last_check) {
      return { status: 'unknown', message: null, response_time_ms: null };
    }
    return {
      status: s.last_check.healthy ? 'healthy' : 'unhealthy',
      message: s.last_check.message,
      response_time_ms: s.last_check.latency_ms,
    };
  }

  function statusColor(status: HealthStatus): string {
    switch (status) {
      case 'healthy':
        return 'var(--cui-secondary)';
      case 'degraded':
        return 'var(--cui-gold)';
      case 'unhealthy':
        return 'var(--cui-danger)';
      case 'unknown':
      case 'notconfigured':
        return 'var(--cui-text-tertiary)';
    }
  }

  function statusIcon(status: HealthStatus) {
    switch (status) {
      case 'healthy':
        return CircleCheck;
      case 'degraded':
        return TriangleAlert;
      case 'unhealthy':
        return CircleAlert;
      case 'unknown':
      case 'notconfigured':
        return CircleHelp;
    }
  }

  function statusSymbol(status: HealthStatus): string {
    switch (status) {
      case 'healthy':
        return '✓';
      case 'degraded':
        return '⚠';
      case 'unhealthy':
        return '✗';
      case 'unknown':
      case 'notconfigured':
        return '•';
    }
  }

  function badgeVariant(status: HealthStatus): 'success' | 'danger' | 'warning' {
    return status === 'healthy' ? 'success' : status === 'unhealthy' ? 'danger' : 'warning';
  }

  let overallStatus = $derived<HealthStatus>(healthData?.overall_status || 'unhealthy');
  let overallColor = $derived(statusColor(overallStatus));
  let OverallIcon = $derived(statusIcon(overallStatus));

  function scheduleTooltipAutoHide() {
    if (hideTimeout) {
      clearTimeout(hideTimeout);
      hideTimeout = null;
    }
    if (showTooltip) {
      hideTimeout = setTimeout(() => {
        showTooltip = false;
        hideTimeout = null;
      }, 4000);
    }
  }

  function toggleTooltip() {
    showTooltip = !showTooltip;
    scheduleTooltipAutoHide();
  }

  function websocketServiceHealth(status: string): ServiceHealth {
    if (status === 'open') {
      return { status: 'healthy', message: 'connected', response_time_ms: null };
    }
    if (status === 'connecting' || status === 'waiting') {
      return { status: 'degraded', message: status, response_time_ms: null };
    }
    return { status: 'healthy', message: 'in-process', response_time_ms: null };
  }

  function buildHealthResponse(
    isLivenessOk: boolean,
    providers: ProviderStatusDto[],
    wsStatus: string,
  ): HealthCheckResponse {
    const providerRows = ['sonarr', 'radarr', 'fshare'].map((plugin) => ({
      plugin,
      service: mapProvider(providers, plugin),
    }));

    const staticHealthy: ServiceHealth = {
      status: 'healthy',
      message: 'in-process',
      response_time_ms: null,
    };

    const wsHealth = websocketServiceHealth(wsStatus);

    let overall: HealthStatus;
    if (!isLivenessOk) {
      overall = 'unhealthy';
    } else if (
      wsHealth.status === 'degraded' ||
      providers.some((p) => p.enabled && p.last_check !== null && !p.last_check.healthy)
    ) {
      overall = 'degraded';
    } else {
      overall = 'healthy';
    }

    return {
      overall_status: overall,
      websocket: wsHealth,
      webhook: staticHealthy,
      sonarr: providerRows.find((r) => r.plugin === 'sonarr')?.service ?? null,
      radarr: providerRows.find((r) => r.plugin === 'radarr')?.service ?? null,
      fshare:
        providerRows.find((r) => r.plugin === 'fshare')?.service ??
        ({ status: 'unknown', message: null, response_time_ms: null } as ServiceHealth),
      fshare_ping: staticHealthy,
      internet_speed: staticHealthy,
      database: staticHealthy,
    };
  }

  $effect(() => {
    const wsStatus = $realtimeStatus;
    if (!hasLoadedOnce) return;
    untrack(() => {
      if (healthData) {
        healthData = buildHealthResponse(livenessOk, providersCache, wsStatus);
      }
    });
  });

  /**
   * v2 probes /api/health (liveness) and /api/providers/status (per-instance
   * last check). Subsequent updates arrive over /api/ws (`provider` & `settings`
   * topics) or on explicit user click refresh — zero background interval polling.
   */
  async function fetchHealthStatus() {
    // Cancel any previous in-flight request (e.g. during rapid navigation)
    if (abortController) abortController.abort();
    abortController = new AbortController();

    const timeoutId = setTimeout(() => abortController?.abort(), 8000);

    try {
      const [health, providers] = await Promise.all([
        get<HealthResponse>('/api/health', { signal: abortController.signal }),
        get<ProviderStatusDto[]>('/api/providers/status', {
          signal: abortController.signal,
        }).catch(() => []),
      ]);
      clearTimeout(timeoutId);

      livenessOk = health.status === 'ok';
      providersCache = providers;
      hasLoadedOnce = true;
      healthData = buildHealthResponse(livenessOk, providersCache, $realtimeStatus);
      isLoading = false;
    } catch (error: unknown) {
      clearTimeout(timeoutId);
      const isAbort = error instanceof DOMException && error.name === 'AbortError';
      if (!isAbort) {
        hasLoadedOnce = false;
        healthData = null;
        isLoading = false;
      }
    }
  }

  async function handleManualRefresh(e?: Event) {
    e?.stopPropagation();
    scheduleTooltipAutoHide();
    isRefreshing = true;
    await fetchHealthStatus();
    isRefreshing = false;
  }

  function applyProviderRealtimeEvents(items: EventItem[]) {
    let unknownInstance = false;
    let changed = false;
    let nextProviders = providersCache;

    for (const { event } of items) {
      if (event.kind !== 'provider_status_changed') continue;
      const idx = nextProviders.findIndex((p) => p.instance_id === event.instance);
      if (idx === -1) {
        unknownInstance = true;
        continue;
      }
      changed = true;
      const current = nextProviders[idx];
      nextProviders = nextProviders.map((p, i) =>
        i === idx
          ? {
              ...p,
              last_check: {
                healthy: event.healthy,
                message: event.message,
                latency_ms: current.last_check?.latency_ms ?? null,
              },
              checked_at: Date.now(),
            }
          : p,
      );
    }

    if (changed) {
      providersCache = nextProviders;
      if (hasLoadedOnce) {
        healthData = buildHealthResponse(livenessOk, providersCache, $realtimeStatus);
      }
    }
    if (unknownInstance) {
      void fetchHealthStatus();
    }
  }

  onMount(() => {
    ensureRealtimeStatusSync();
    void fetchHealthStatus();

    const socket = realtime();
    stopSubscriptions = [
      socket.subscribe('provider', {
        onEvents: (items) => applyProviderRealtimeEvents(items),
        onResync: () => {
          void fetchHealthStatus();
        },
      }),
      socket.subscribe('settings', {
        onEvents: (items) => {
          if (
            items.some(
              (item) =>
                item.event.kind === 'settings_changed' && item.event.section === 'plugin_instances',
            )
          ) {
            void fetchHealthStatus();
          }
        },
        onResync: () => {
          void fetchHealthStatus();
        },
      }),
    ];
  });

  onDestroy(() => {
    for (const stop of stopSubscriptions) stop();
    stopSubscriptions = [];
    if (hideTimeout) clearTimeout(hideTimeout);
    if (abortController) abortController.abort();
  });

  // Portal action: move the tooltip to document.body to escape stacking contexts
  function portal(node: HTMLElement) {
    const originalParent = node.parentElement;
    document.body.appendChild(node);

    return {
      destroy() {
        if (originalParent && node.parentElement === document.body) {
          originalParent.appendChild(node);
        }
      },
    };
  }
</script>

{#if !showDetails}
  <!-- Compact status dot (header) -->
  <div
    class="status-checker-compact"
    onclick={toggleTooltip}
    onkeydown={(e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        toggleTooltip();
      } else if (e.key === 'Escape' && showTooltip) {
        e.preventDefault();
        showTooltip = false;
      }
    }}
    role="button"
    tabindex="0"
    aria-expanded={showTooltip}
    aria-label="System health status"
    title="Click to view system health"
  >
    <span class="status-dot-health" style="background: {overallColor}; color: {overallColor};"
    ></span>
  </div>

  <!-- Tooltip rendered outside to escape stacking context -->
  {#if showTooltip}
    <div
      use:portal
      class="status-tooltip"
      style="top: 72px; right: 12px;"
      transition:animeFade={{ duration: 150 }}
    >
      {#if isLoading}
        <div class="tooltip-header">
          <span aria-hidden="true" class="health-icon rotating"><RefreshCw size="1em" /></span>
          <span>Loading...</span>
        </div>
      {:else if healthData}
        <div class="tooltip-header">
          <span aria-hidden="true" class="health-icon"><OverallIcon size="1em" /></span>
          <span class="tooltip-title">System: {overallStatus.toUpperCase()}</span>
          <button
            type="button"
            class="refresh-btn"
            onclick={handleManualRefresh}
            aria-label="Refresh system health"
            title="Refresh health status"
            disabled={isRefreshing}
          >
            <span aria-hidden="true" class="health-icon" class:rotating={isRefreshing}
              ><RefreshCw size="1em" /></span
            >
          </button>
        </div>
        <div class="tooltip-services">
          <div class="service-row">
            <span aria-hidden="true" class="health-icon"><Wifi size="1em" /></span>
            <span>WebSocket</span>
            <span class="service-status" style="color: {statusColor(healthData.websocket.status)};">
              {statusSymbol(healthData.websocket.status)}
              {#if healthData.websocket.message}
                {healthData.websocket.message}
              {/if}
            </span>
          </div>

          {#if healthData.webhook}
            <div class="service-row">
              <span aria-hidden="true" class="health-icon"><Webhook size="1em" /></span>
              <span>Webhook</span>
              <span class="service-status" style="color: {statusColor(healthData.webhook.status)};">
                {statusSymbol(healthData.webhook.status)}
                {#if healthData.webhook.message}
                  {healthData.webhook.message}
                {/if}
              </span>
            </div>
          {/if}

          {#if healthData.sonarr}
            <div class="service-row">
              <span aria-hidden="true" class="health-icon"><Tv size="1em" /></span>
              <span>Sonarr</span>
              <span class="service-status" style="color: {statusColor(healthData.sonarr.status)};">
                {statusSymbol(healthData.sonarr.status)}
                {#if healthData.sonarr.response_time_ms}
                  {healthData.sonarr.response_time_ms}ms
                {/if}
              </span>
            </div>
          {/if}

          {#if healthData.radarr}
            <div class="service-row">
              <span aria-hidden="true" class="health-icon"><Film size="1em" /></span>
              <span>Radarr</span>
              <span class="service-status" style="color: {statusColor(healthData.radarr.status)};">
                {statusSymbol(healthData.radarr.status)}
                {#if healthData.radarr.response_time_ms}
                  {healthData.radarr.response_time_ms}ms
                {/if}
              </span>
            </div>
          {/if}

          <div class="service-row">
            <span aria-hidden="true" class="health-icon"><Cloud size="1em" /></span>
            <span>Fshare</span>
            <span class="service-status" style="color: {statusColor(healthData.fshare.status)};">
              {statusSymbol(healthData.fshare.status)}
            </span>
          </div>

          {#if healthData.fshare_ping}
            <div class="service-row">
              <span aria-hidden="true" class="health-icon"><Activity size="1em" /></span>
              <span>Fshare Ping</span>
              <span
                class="service-status"
                style="color: {statusColor(healthData.fshare_ping.status)};"
              >
                {statusSymbol(healthData.fshare_ping.status)}
                {#if healthData.fshare_ping.message}
                  {healthData.fshare_ping.message}
                {/if}
              </span>
            </div>
          {/if}

          {#if healthData.internet_speed}
            <div class="service-row">
              <span aria-hidden="true" class="health-icon"><Gauge size="1em" /></span>
              <span>Internet Speed</span>
              <span
                class="service-status"
                style="color: {statusColor(healthData.internet_speed.status)};"
              >
                {statusSymbol(healthData.internet_speed.status)}
                {healthData.internet_speed.message || 'N/A'}
              </span>
            </div>
          {/if}
        </div>
      {:else}
        <div class="tooltip-header">
          <span aria-hidden="true" class="health-icon"><CircleAlert size="1em" /></span>
          <span class="tooltip-title">Failed to load</span>
          <button
            type="button"
            class="refresh-btn"
            onclick={handleManualRefresh}
            aria-label="Retry health check"
            title="Retry health check"
            disabled={isRefreshing}
          >
            <span aria-hidden="true" class="health-icon" class:rotating={isRefreshing}
              ><RefreshCw size="1em" /></span
            >
          </button>
        </div>
      {/if}
    </div>
  {/if}
{:else}
  <!-- Detailed status panel -->
  <div class="status-checker-detailed">
    <div class="detailed-toolbar">
      <button
        type="button"
        class="refresh-panel-btn"
        onclick={handleManualRefresh}
        disabled={isLoading || isRefreshing}
        aria-label="Refresh health status"
      >
        <span aria-hidden="true" class="health-icon" class:rotating={isRefreshing}
          ><RefreshCw size="1em" /></span
        >
        <span>Refresh</span>
      </button>
    </div>
    {#if isLoading}
      <div class="loading-state">
        <span aria-hidden="true" class="health-icon rotating"><RefreshCw size="1em" /></span>
        <span>Checking system health...</span>
      </div>
    {:else if healthData}
      <div class="status-grid">
        <div class="status-card">
          <div class="card-header">
            <span aria-hidden="true" class="health-icon"><Wifi size="1em" /></span>
            <span class="service-name">WebSocket</span>
          </div>
          <div class="card-body">
            <div class="card-badge-row">
              <Badge variant={badgeVariant(healthData.websocket.status)}>
                {healthData.websocket.status}
              </Badge>
            </div>
            {#if healthData.websocket.message}
              <p class="status-message">{healthData.websocket.message}</p>
            {/if}
          </div>
        </div>

        {#if healthData.sonarr}
          <div class="status-card">
            <div class="card-header">
              <span aria-hidden="true" class="health-icon"><Tv size="1em" /></span>
              <span class="service-name">Sonarr</span>
            </div>
            <div class="card-body">
              <div class="card-badge-row">
                <Badge variant={badgeVariant(healthData.sonarr.status)}>
                  {healthData.sonarr.status}
                </Badge>
                {#if healthData.sonarr.response_time_ms !== null}
                  <span class="latency-pill">{healthData.sonarr.response_time_ms}ms</span>
                {/if}
              </div>
              {#if healthData.sonarr.message}
                <p class="status-message">{healthData.sonarr.message}</p>
              {/if}
            </div>
          </div>
        {/if}

        {#if healthData.radarr}
          <div class="status-card">
            <div class="card-header">
              <span aria-hidden="true" class="health-icon"><Film size="1em" /></span>
              <span class="service-name">Radarr</span>
            </div>
            <div class="card-body">
              <div class="card-badge-row">
                <Badge variant={badgeVariant(healthData.radarr.status)}>
                  {healthData.radarr.status}
                </Badge>
                {#if healthData.radarr.response_time_ms !== null}
                  <span class="latency-pill">{healthData.radarr.response_time_ms}ms</span>
                {/if}
              </div>
              {#if healthData.radarr.message}
                <p class="status-message">{healthData.radarr.message}</p>
              {/if}
            </div>
          </div>
        {/if}

        <div class="status-card">
          <div class="card-header">
            <span aria-hidden="true" class="health-icon"><Cloud size="1em" /></span>
            <span class="service-name">Fshare</span>
          </div>
          <div class="card-body">
            <div class="card-badge-row">
              <Badge variant={badgeVariant(healthData.fshare.status)}>
                {healthData.fshare.status}
              </Badge>
              {#if healthData.fshare.response_time_ms !== null}
                <span class="latency-pill">{healthData.fshare.response_time_ms}ms</span>
              {/if}
            </div>
            {#if healthData.fshare.message}
              <p class="status-message">{healthData.fshare.message}</p>
            {/if}
          </div>
        </div>

        <div class="status-card">
          <div class="card-header">
            <span aria-hidden="true" class="health-icon"><Gauge size="1em" /></span>
            <span class="service-name">Internet Speed</span>
          </div>
          <div class="card-body">
            <div class="card-badge-row">
              <Badge variant={badgeVariant(healthData.internet_speed.status)}>
                {healthData.internet_speed.status}
              </Badge>
            </div>
            {#if healthData.internet_speed.message}
              <p class="status-message">{healthData.internet_speed.message}</p>
            {/if}
          </div>
        </div>

        <div class="status-card">
          <div class="card-header">
            <span aria-hidden="true" class="health-icon"><Database size="1em" /></span>
            <span class="service-name">Database</span>
          </div>
          <div class="card-body">
            <div class="card-badge-row">
              <Badge variant={badgeVariant(healthData.database.status)}>
                {healthData.database.status}
              </Badge>
            </div>
            {#if healthData.database.message}
              <p class="status-message">{healthData.database.message}</p>
            {/if}
          </div>
        </div>
      </div>
    {:else}
      <div class="error-state">
        <span aria-hidden="true" class="health-icon"><CircleAlert size="1em" /></span>
        <span>Failed to load health status</span>
      </div>
    {/if}
  </div>
{/if}

<style>
  /* Compact Status (Header) */
  .status-checker-compact {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .status-checker-compact:hover {
    background: var(--cui-surface-hover);
    border-color: var(--cui-glass-border-active);
    transform: scale(1.05);
  }

  .status-dot-health {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    animation: pulse 2s ease-in-out infinite;
    box-shadow: 0 0 10px currentColor;
  }

  @keyframes pulse {
    0%,
    100% {
      opacity: 1;
      transform: scale(1);
    }
    50% {
      opacity: 0.6;
      transform: scale(1.1);
    }
  }

  /* Tooltip */
  .status-tooltip {
    position: fixed;
    width: min(340px, calc(100vw - 24px));
    min-width: 0;
    max-width: calc(100vw - 24px);
    max-height: calc(100dvh - 88px);
    overflow-y: auto;
    overflow-x: hidden;
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid var(--cui-glass-border-active);
    border-radius: var(--cui-radius-card, 12px);
    padding: 0;
    z-index: var(--cui-z-modal);
    font-family: var(--cui-font-mono);
    box-shadow: var(--cui-shadow-glass), var(--cui-glow-primary);
  }

  .status-tooltip::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
  }

  .tooltip-header {
    position: sticky;
    top: 0;
    z-index: var(--cui-z-raised);
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-1));
    border-bottom: 1px solid color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    font-size: 0.7rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.1em;
    color: var(--cui-primary);
  }

  .tooltip-title {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .refresh-btn {
    display: inline-grid;
    place-items: center;
    width: 26px;
    height: 26px;
    flex-shrink: 0;
    padding: 0;
    background: transparent;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    color: var(--cui-primary);
    cursor: pointer;
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .refresh-btn:hover,
  .refresh-btn:focus-visible {
    background: color-mix(in srgb, var(--cui-primary) 15%, transparent);
    border-color: var(--cui-primary);
  }

  .refresh-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .detailed-toolbar {
    display: flex;
    justify-content: flex-end;
    margin-bottom: 0.75rem;
  }

  .refresh-panel-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.4rem 0.75rem;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .refresh-panel-btn:hover,
  .refresh-panel-btn:focus-visible {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }

  .refresh-panel-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .refresh-panel-btn .health-icon {
    font-size: 1rem;
  }

  .tooltip-header .health-icon {
    font-size: 1rem;
  }

  .tooltip-services {
    display: flex;
    flex-direction: column;
    padding: 0.75rem 0.9rem;
    gap: 0.55rem;
    min-width: 0;
  }

  .service-row {
    position: relative;
    z-index: var(--cui-z-base);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem 0.65rem;
    min-width: 0;
    font-size: 0.75rem;
    padding: 0.5rem 0.65rem;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-primary) 4%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 16%, var(--cui-glass-border));
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .service-row:hover {
    background: color-mix(in srgb, var(--cui-primary) 9%, transparent);
    border-color: var(--cui-glass-border-active);
  }

  .service-row .health-icon {
    font-size: 1.05rem;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .service-row span:nth-child(2) {
    flex: 1 1 auto;
    min-width: 0;
    color: var(--cui-text-primary);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .service-status {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 700;
    line-height: 1.35;
    font-variant-numeric: tabular-nums;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    padding: 0.22rem 0.5rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    min-width: 0;
    max-width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
    word-break: break-word;
    text-align: right;
  }

  /* Detailed Status (Settings Page) */
  .status-checker-detailed {
    width: 100%;
    min-width: 0;
  }

  .loading-state,
  .error-state {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    padding: 2rem;
    color: var(--cui-text-secondary);
    font-size: 0.9rem;
  }

  .loading-state .health-icon,
  .error-state .health-icon {
    font-size: 1.5rem;
  }

  .health-icon {
    display: inline-flex;
  }

  .rotating {
    animation: rotate 1s linear infinite;
  }

  @keyframes rotate {
    from {
      transform: rotate(0deg);
    }
    to {
      transform: rotate(360deg);
    }
  }

  .status-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 220px), 1fr));
    gap: 1rem;
    align-items: stretch;
  }

  .status-card {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.75rem;
    min-width: 0;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: 1rem 1.1rem;
    box-shadow: var(--cui-shadow-glass);
    transition:
      background var(--cui-duration-base) var(--cui-ease-standard),
      border-color var(--cui-duration-base) var(--cui-ease-standard);
  }

  .status-card:hover {
    background: var(--cui-surface-2);
    border-color: var(--cui-glass-border-active);
  }

  .card-header {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    min-width: 0;
  }

  .card-header .health-icon {
    font-size: 1.35rem;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .service-name {
    font-size: 0.85rem;
    font-weight: 700;
    line-height: 1.3;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-primary);
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .card-body {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.5rem;
    min-width: 0;
  }

  .card-badge-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }

  .latency-pill {
    font: 700 0.68rem/1.3 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    padding: 2px 6px;
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }

  .status-message {
    font-size: 0.78rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
    margin: 0;
    min-width: 0;
    max-width: 100%;
    overflow-wrap: anywhere;
    word-break: break-word;
  }
</style>
