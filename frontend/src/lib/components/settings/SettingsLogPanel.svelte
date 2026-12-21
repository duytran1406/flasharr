<!-- Lucian UX/UI Prompt #166 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#166 -->
<script lang="ts">
  import {
    CircleAlert,
    CircleCheck,
    CloudDownload,
    History,
    Hourglass,
    Inbox,
    Terminal,
    Trash2,
  } from 'lucide-svelte';
  import type { ActivityEvent, LogEntry } from '$lib/stores/system';

  type LogCategory = 'services' | 'system';

  interface Props {
    activeCategory: LogCategory;
    logs: LogEntry[];
    activities: ActivityEvent[];
    onClearLogs?: () => void;
  }

  let { activeCategory = $bindable(), logs, activities, onClearLogs }: Props = $props();

  let errorsOnly = $state(false);

  const visibleLogs = $derived(
    errorsOnly ? logs.filter((entry) => entry.level.toUpperCase() === 'ERROR') : logs,
  );
  const visibleActivities = $derived(
    errorsOnly ? activities.filter((item) => item.kind === 'failed') : activities,
  );

  const activityIcons: Record<string, typeof CloudDownload> = {
    queued: CloudDownload,
    completed: CircleCheck,
    failed: CircleAlert,
  };

  const categories: { id: LogCategory; label: string; icon: typeof History }[] = [
    { id: 'services', label: 'System Log', icon: Terminal },
    { id: 'system', label: 'Activity', icon: History },
  ];

  function handleTabKeydown(event: KeyboardEvent, index: number) {
    if (!['ArrowLeft', 'ArrowRight'].includes(event.key)) return;
    event.preventDefault();
    const next =
      (index + (event.key === 'ArrowRight' ? 1 : categories.length - 1)) % categories.length;
    activeCategory = categories[next].id;
    queueMicrotask(() =>
      document.getElementById(`settings-log-tab-${categories[next].id}`)?.focus(),
    );
  }
</script>

<aside class="log-panel">
  <div class="log-panel-header">
    <div class="log-toggle" role="tablist" aria-label="Settings events">
      {#each categories as category, index (category.id)}
        <button
          id={`settings-log-tab-${category.id}`}
          class="log-tab"
          class:active={activeCategory === category.id}
          role="tab"
          aria-selected={activeCategory === category.id}
          aria-controls="settings-log-panel"
          tabindex={activeCategory === category.id ? 0 : -1}
          onclick={() => (activeCategory = category.id)}
          onkeydown={(event) => handleTabKeydown(event, index)}
          ><category.icon size={16} aria-hidden="true" />
          {category.label}</button
        >
      {/each}
    </div>
    <div class="log-header-actions">
      <button
        type="button"
        class="u166-filter"
        aria-pressed={errorsOnly}
        onclick={() => (errorsOnly = !errorsOnly)}
      >
        Errors only
      </button>
      {#if activeCategory === 'services'}
        <button
          type="button"
          class="btn-clear-log"
          onclick={onClearLogs}
          title="Clear local log view"
          aria-label="Clear local log view"><Trash2 size={16} aria-hidden="true" /></button
        >
      {/if}
    </div>
  </div>

  <div
    id="settings-log-panel"
    class="log-panel-body"
    role="tabpanel"
    aria-labelledby={`settings-log-tab-${activeCategory}`}
  >
    {#if activeCategory === 'services'}
      {#if visibleLogs.length === 0}
        <div class="log-empty">
          <Hourglass size={16} aria-hidden="true" />
          {errorsOnly ? 'No error lines in current stream.' : 'Waiting for system signals...'}
        </div>
      {:else}
        {#each visibleLogs as log, idx (`${idx}:${log.timestamp}:${log.level}`)}
          <div class="log-line {log.level.toLowerCase()}">
            <span class="log-ts">[{log.timestamp}]</span><span class="log-lvl">{log.level}</span
            ><span class="log-msg">{log.message}</span>
          </div>
        {/each}
      {/if}
    {:else}
      <div class="activity-feed">
        {#if visibleActivities.length === 0}
          <div class="log-empty">
            <Inbox size={16} aria-hidden="true" />
            {errorsOnly ? 'No failed activities.' : 'No recent activity'}
          </div>
        {:else}
          {#each visibleActivities as activity, idx (`${idx}:${activity.timestamp}:${activity.kind}`)}
            {@const ActivityIcon = activityIcons[activity.kind] ?? CircleAlert}
            <div class="activity-item" class:failed={activity.kind === 'failed'}>
              <div class="activity-icon">
                <ActivityIcon size={16} aria-hidden="true" />
              </div>
              <div class="activity-content">
                <span class="activity-msg">{activity.message}</span><span class="activity-time"
                  >{activity.timestamp}</span
                >
              </div>
            </div>
          {/each}
        {/if}
      </div>
    {/if}
  </div>

  <div class="log-panel-footer">
    <span class="dot-pulse" aria-hidden="true"></span>
    <span class="log-status" aria-live="polite">
      Showing {activeCategory === 'services' ? visibleLogs.length : visibleActivities.length} lines ·
      Live stream via /api/ws · Clear affects this browser only
    </span>
  </div>
</aside>

<style>
  .log-panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    max-width: 100%;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    overflow: hidden;
  }

  .log-panel-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.55rem 0.85rem;
    border-bottom: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  .log-toggle {
    display: inline-flex;
    align-items: center;
    height: 38px;
    gap: 2px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    padding: 4px;
  }

  .log-tab {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    height: 30px;
    padding: 0 0.78rem;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm, 6px);
    background: transparent;
    color: var(--cui-text-tertiary);
    font-size: 0.72rem;
    font-weight: 800;
    font-family: var(--cui-font-mono);
    letter-spacing: 0.07em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .log-tab:hover:not(.active) {
    color: var(--cui-text-secondary);
  }

  .log-tab.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
    box-shadow: 0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent);
    color: var(--cui-primary);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }

  .log-header-actions {
    display: flex;
    align-items: center;
    gap: 0.35rem;
  }

  .u166-filter {
    min-height: 44px;
    padding: 0 0.65rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font: 700 0.66rem/1 var(--cui-font-mono);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      background 0.2s var(--cui-ease-standard),
      border-color 0.2s var(--cui-ease-standard),
      color 0.2s var(--cui-ease-standard),
      transform 0.25s var(--cui-ease-standard);
  }

  .u166-filter:hover {
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    color: var(--cui-text-primary);
  }

  .u166-filter[aria-pressed='true'] {
    background: color-mix(in srgb, var(--cui-danger) 16%, var(--cui-surface-0));
    border-color: var(--cui-danger);
    color: var(--cui-danger);
  }

  .u166-filter:active {
    transform: scale(0.97);
  }

  .btn-clear-log {
    width: 44px;
    height: 44px;
    border-radius: 6px;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .btn-clear-log:hover {
    color: var(--cui-danger);
    border-color: var(--cui-danger);
  }

  .log-tab:focus-visible,
  .u166-filter:focus-visible,
  .btn-clear-log:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .log-panel-body {
    flex: 1;
    min-width: 0;
    max-width: 100%;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0.65rem;
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    line-height: 1.65;
  }

  .log-empty {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    height: 100%;
    color: var(--cui-text-tertiary);
    font-size: 0.72rem;
  }

  .log-line {
    max-width: 100%;
    padding: 0.15rem 0.4rem;
    border-radius: var(--cui-radius-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    animation: u166-line 0.35s var(--cui-ease-standard);
  }

  @keyframes u166-line {
    from {
      transform: translateY(10px);
      opacity: 0;
    }
    to {
      transform: translateY(0);
      opacity: 1;
    }
  }

  .log-line:hover,
  .activity-item:hover {
    background: var(--cui-surface-hover);
  }

  .log-ts {
    color: var(--cui-text-tertiary);
    margin-right: 0.4rem;
  }

  .log-lvl {
    font-weight: 800;
    margin-right: 0.4rem;
    min-width: 36px;
    display: inline-block;
  }

  .log-msg {
    color: var(--cui-text-primary);
  }

  .log-line.info .log-lvl {
    color: var(--cui-primary);
  }

  .log-line.warn .log-lvl {
    color: var(--cui-gold);
  }

  .log-line.error .log-lvl {
    color: var(--cui-danger);
  }

  .log-line.debug .log-lvl {
    color: var(--cui-text-secondary);
  }

  .activity-feed {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .activity-item {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    padding: 0.5rem;
    border-radius: var(--cui-radius-sm);
  }

  .activity-icon {
    width: 24px;
    height: 24px;
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .activity-icon :global(svg) {
    color: var(--cui-primary);
  }

  .activity-item.failed .activity-icon {
    background: color-mix(in srgb, var(--cui-danger) 14%, transparent);
  }

  .activity-item.failed :global(svg) {
    color: var(--cui-danger);
  }

  .activity-content {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .activity-msg {
    font-size: 0.68rem;
    color: var(--cui-text-primary);
    line-height: 1.4;
    overflow: hidden;
    text-overflow: ellipsis;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .activity-time {
    font-size: 0.6rem;
    color: var(--cui-text-tertiary);
  }

  .log-panel-footer {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.4rem 0.75rem;
    border-top: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  .log-status {
    font-size: 0.6rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    letter-spacing: 0.05em;
  }

  .dot-pulse {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-success);
    animation: dot-blink 1.5s ease-in-out infinite;
  }

  @keyframes dot-blink {
    50% {
      opacity: 0.3;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .log-tab,
    .u166-filter,
    .btn-clear-log {
      transition: none;
    }
    .dot-pulse,
    .log-line {
      animation: none;
    }
  }

  @media (max-width: 767px) {
    .log-panel-header,
    .log-panel-footer {
      padding-inline: 0.65rem;
    }
  }

  @media (max-width: 480px) {
    .log-panel-header {
      align-items: stretch;
      flex-direction: column;
      gap: 0.5rem;
    }
    .log-toggle {
      width: 100%;
    }
    .log-tab {
      flex: 1;
      justify-content: center;
      padding-inline: 0.45rem;
    }
  }
</style>
