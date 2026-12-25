<!-- Lucian UX/UI Prompt #072 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#072 -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import { resolve } from '$app/paths';
  import {
    ArrowRight,
    Bell,
    Check,
    ChevronDown,
    Info,
    Trash2,
    TriangleAlert,
    X,
  } from 'lucide-svelte';
  import {
    toasts as defaultToasts,
    type ToastHistoryItem,
    type ToastType,
  } from '$lib/stores/toasts';

  interface Props {
    panelId?: string;
    store?: typeof defaultToasts;
    mode?: 'both' | 'trigger' | 'panel';
  }

  let {
    panelId = 'app-notification-center',
    store = defaultToasts,
    mode = 'both',
  }: Props = $props();

  const historyStore = $derived(store.history);
  const history = $derived($historyStore);
  let expandedDetails = new SvelteMap<string, boolean>();
  let revealingIds = new SvelteSet<string>();
  let fallbackOpen = $state(false);
  let panelEl: HTMLElement | undefined = $state();
  const pendingTimers = new SvelteSet<ReturnType<typeof setTimeout>>();

  $effect(() => {
    // Clean up expanded flags for cleared items.
    const ids = new Set(history.map((item) => item.id));
    for (const key of [...expandedDetails.keys()]) {
      if (!ids.has(key)) expandedDetails.delete(key);
    }
  });

  const activeItems = $derived(history.filter((item) => !item.dismissed));
  const dismissedCount = $derived(history.length - activeItems.length);
  const unreadCount = $derived(history.filter((item) => !item.read).length);
  const isClear = $derived(activeItems.length === 0);

  const countLabel = $derived(
    activeItems.length === 0
      ? ''
      : `${activeItems.length} ${activeItems.length === 1 ? 'alert' : 'alerts'}`,
  );

  function toneVar(type: ToastType): string {
    if (type === 'error') return 'var(--cui-danger)';
    if (type === 'warning') return 'var(--cui-warning)';
    if (type === 'success') return 'var(--cui-success)';
    return 'var(--cui-primary)';
  }

  function defaultTitle(type: ToastType): string {
    if (type === 'error') return 'Error';
    if (type === 'warning') return 'Warning';
    if (type === 'success') return 'Success';
    return 'Notice';
  }

  function supportsPopover(el: HTMLElement | undefined): el is HTMLElement & {
    showPopover: () => void;
    hidePopover: () => void;
  } {
    return Boolean(el && typeof (el as { showPopover?: unknown }).showPopover === 'function');
  }

  function closePanel() {
    if (supportsPopover(panelEl)) {
      try {
        if (panelEl.matches?.(':popover-open')) {
          panelEl.hidePopover();
        }
      } catch {
        // Ignore environments without complete Popover API support.
      }
    }
    fallbackOpen = false;
  }

  function onTriggerClick() {
    if (mode === 'trigger' || supportsPopover(panelEl)) return;
    fallbackOpen = !fallbackOpen;
    if (fallbackOpen) store.markAllRead();
  }

  function onPanelToggle(event: Event) {
    const newState = (event as Event & { newState?: string }).newState;
    if (newState === 'open') {
      store.markAllRead();
    }
  }

  function scheduleTimer(fn: () => void, ms: number) {
    const timer = setTimeout(() => {
      pendingTimers.delete(timer);
      fn();
    }, ms);
    pendingTimers.add(timer);
  }

  function isReducedMotion(): boolean {
    return (
      typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
    );
  }

  function dismissItem(item: ToastHistoryItem, index: number) {
    const visibleIds = activeItems.map((it) => it.id);
    const posInVisible = visibleIds.indexOf(item.id);
    const nextFocusId =
      posInVisible >= 0
        ? (visibleIds[posInVisible + 1] ?? visibleIds[posInVisible - 1] ?? null)
        : (activeItems[index + 1]?.id ?? activeItems[index - 1]?.id ?? null);

    store.dismissHistory(item.id);

    if (nextFocusId) {
      queueMicrotask(() => {
        const nextBtn = panelEl?.querySelector<HTMLButtonElement>(
          `[data-dismiss-id="${nextFocusId}"]`,
        );
        nextBtn?.focus({ preventScroll: true });
      });
    } else {
      scheduleTimer(
        () => {
          const againBtn = panelEl?.querySelector<HTMLButtonElement>('.u072-again');
          againBtn?.focus({ preventScroll: true });
        },
        isReducedMotion() ? 0 : 500,
      );
    }
  }

  function toggleDetails(id: string) {
    expandedDetails.set(id, !expandedDetails.get(id));
  }

  function activateAction(item: ToastHistoryItem) {
    store.markRead(item.id);
    closePanel();
    item.onClick?.();
  }

  function restoreAll() {
    const dismissed = history.filter((item) => item.dismissed);
    if (dismissed.length === 0) return;

    if (isReducedMotion()) {
      store.restoreHistory();
      queueMicrotask(() => {
        const firstBtn = panelEl?.querySelector<HTMLButtonElement>('.u072-x');
        firstBtn?.focus({ preventScroll: true });
      });
      return;
    }

    for (const item of dismissed) {
      revealingIds.add(item.id);
    }
    store.restoreHistory();
    dismissed.forEach((item, i) => {
      scheduleTimer(() => {
        revealingIds.delete(item.id);
      }, i * 90);
    });
    scheduleTimer(() => {
      const firstBtn = panelEl?.querySelector<HTMLButtonElement>('.u072-x');
      firstBtn?.focus({ preventScroll: true });
    }, 200);
  }

  function clearAll() {
    expandedDetails.clear();
    revealingIds.clear();
    store.clearHistory();
  }

  onDestroy(() => {
    for (const timer of pendingTimers) clearTimeout(timer);
    pendingTimers.clear();
  });
</script>

{#if mode === 'both' || mode === 'trigger'}
  <button
    type="button"
    class="notif-trigger stat-pill"
    class:has-unread={unreadCount > 0}
    popovertarget={panelId}
    onclick={onTriggerClick}
    aria-label={unreadCount > 0 ? `Notifications (${unreadCount} unread)` : 'Notifications'}
    title="Notifications"
  >
    <Bell size={16} aria-hidden="true" />
    <span class="sr-only">Notifications:</span>
    <span class="stat-value notif-count" data-unread={unreadCount > 0 ? 'true' : undefined}>
      {unreadCount > 0 ? unreadCount : activeItems.length}
    </span>
  </button>
{/if}

{#if mode === 'both' || mode === 'panel'}
  <section
    bind:this={panelEl}
    id={panelId}
    popover="auto"
    class="u072 u072-panel"
    class:is-clear={isClear}
    class:is-fallback-open={fallbackOpen}
    aria-label="Notification center"
    ontoggle={onPanelToggle}
  >
    <div class="u072-head">
      <div class="u072-head-title">
        <h2>Notifications</h2>
        {#if countLabel}
          <small class="u072-n" aria-live="polite">{countLabel}</small>
        {/if}
      </div>
      {#if history.length > 0}
        <button
          type="button"
          class="u072-clear"
          onclick={clearAll}
          aria-label="Clear all notifications"
        >
          <Trash2 size={13} aria-hidden="true" />
          <span>Clear</span>
        </button>
      {/if}
    </div>

    <div class="u072-body">
      <ul class="u072-list">
        {#each history as item, i (item.id)}
          {@const isGone = item.dismissed || revealingIds.has(item.id)}
          {@const isExpanded = Boolean(expandedDetails.get(item.id))}
          {@const title = item.title || defaultTitle(item.type)}
          <li class="u072-it" class:gone={isGone} inert={isGone}>
            <div>
              <div
                class="u072-a"
                role={item.type === 'error' ? 'alert' : 'status'}
                style:--c={toneVar(item.type)}
              >
                <span class="u072-ic" aria-hidden="true">
                  {#if item.type === 'error'}
                    <TriangleAlert size={15} />
                  {:else if item.type === 'warning'}
                    <TriangleAlert size={15} />
                  {:else if item.type === 'success'}
                    <Check size={15} />
                  {:else}
                    <Info size={15} />
                  {/if}
                </span>

                <div class="u072-tx">
                  <div class="u072-tx-head">
                    <div class="u072-tx-title">
                      <b>{title}</b>
                      {#if item.status}
                        <span class="u072-status">{item.status}</span>
                      {/if}
                    </div>
                    <span class="u072-time">{item.timestamp}</span>
                  </div>
                  <p>{item.message}</p>

                  {#if item.onClick || item.href || item.details}
                    <div class="u072-controls">
                      {#if item.href && !item.onClick}
                        <a
                          class="u072-act"
                          href={resolve(item.href as '/')}
                          onclick={() => {
                            store.markRead(item.id);
                            closePanel();
                          }}
                        >
                          <span>{item.actionLabel ?? 'Open'}</span>
                          <ArrowRight size={12} aria-hidden="true" />
                        </a>
                      {:else if item.onClick}
                        <button type="button" class="u072-act" onclick={() => activateAction(item)}>
                          <span>{item.actionLabel ?? 'Open'}</span>
                          <ArrowRight size={12} aria-hidden="true" />
                        </button>
                        {#if item.href}
                          <a
                            class="u072-act u072-act-link"
                            href={resolve(item.href as '/')}
                            onclick={() => {
                              store.markRead(item.id);
                              closePanel();
                            }}
                          >
                            <span>View page</span>
                            <ArrowRight size={12} aria-hidden="true" />
                          </a>
                        {/if}
                      {/if}
                      {#if item.details}
                        <button
                          type="button"
                          class="u072-more"
                          aria-expanded={isExpanded}
                          onclick={() => toggleDetails(item.id)}
                        >
                          <span>{isExpanded ? 'Hide' : 'Details'}</span>
                          <ChevronDown size={12} aria-hidden="true" />
                        </button>
                      {/if}
                    </div>
                  {/if}

                  {#if item.details}
                    <div class="u072-log" class:on={isExpanded}>
                      <div>
                        <code>{item.details}</code>
                      </div>
                    </div>
                  {/if}
                </div>

                <button
                  type="button"
                  class="u072-x"
                  data-dismiss-id={item.id}
                  onclick={() => dismissItem(item, i)}
                  aria-label={`Dismiss ${title} notification`}
                >
                  <X size={13} aria-hidden="true" />
                </button>
              </div>
            </div>
          </li>
        {/each}
      </ul>

      <div class="u072-calm" aria-hidden={!isClear}>
        <i aria-hidden="true">
          <Check size={24} />
        </i>
        <b>{history.length === 0 ? 'No notifications yet' : "You're all caught up"}</b>
        {#if history.length === 0}
          <p>Background Smart Search, Dubbing updates, and alerts appear here.</p>
        {/if}
        {#if dismissedCount > 0}
          <button type="button" class="u072-again" tabindex={isClear ? 0 : -1} onclick={restoreAll}>
            Show alerts again
          </button>
        {/if}
      </div>
    </div>
  </section>
{/if}

<style>
  .notif-trigger {
    position: relative;
    padding: 0 var(--cui-space-sm);
    height: var(--cui-control-height);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      box-shadow var(--cui-duration-fast) var(--cui-ease-out);
  }
  .notif-trigger.has-unread {
    color: var(--cui-primary);
    border-color: var(--cui-border-accent-soft);
    background: var(--cui-surface-focus);
  }
  @media (hover: hover) {
    .notif-trigger:hover {
      color: var(--cui-primary);
      border-color: var(--cui-border-accent-hover);
      box-shadow: var(--cui-control-glow);
    }
  }
  .notif-trigger:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }
  .notif-count {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .notif-count[data-unread='true'] {
    color: var(--cui-primary);
  }

  .u072 {
    position: fixed;
    inset: calc(var(--cui-header-height) + var(--cui-space-xs)) var(--cui-screen-margin) auto auto;
    margin: 0;
    padding: 18px 14px 14px;
    width: min(380px, calc(100vw - 2 * var(--cui-screen-margin)));
    max-height: min(560px, calc(100dvh - var(--cui-header-height) - var(--cui-space-lg)));
    display: flex;
    flex-direction: column;
    border: 1px solid var(--cui-glass-border);
    border-top-color: var(--cui-glass-border-active);
    border-radius: var(--cui-radius-card);
    background: var(--cui-surface-1);
    color: var(--cui-text-primary);
    box-shadow: var(--cui-shadow-overlay);
    overflow: hidden;
  }
  .u072:not(:popover-open):not(.is-fallback-open) {
    display: none;
  }
  .u072.is-fallback-open {
    z-index: var(--cui-z-popover);
  }

  @media (prefers-reduced-motion: no-preference) {
    .u072-panel {
      opacity: 0;
      transform: translateY(-6px) scale(0.97);
      transform-origin: top right;
      transition:
        opacity 0.16s var(--cui-ease-out),
        transform 0.3s var(--cui-ease-spring),
        display 0.3s allow-discrete,
        overlay 0.3s allow-discrete;
    }
    .u072-panel:popover-open {
      opacity: 1;
      transform: none;
    }
    @starting-style {
      .u072-panel:popover-open {
        opacity: 0;
        transform: translateY(-6px) scale(0.97);
      }
    }
  }

  .u072-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0 4px 12px;
    flex: none;
  }
  .u072-head-title {
    display: flex;
    align-items: baseline;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .u072-head h2 {
    margin: 0;
    font: 800 var(--cui-text-lg)/1.1 var(--cui-font-heading);
    letter-spacing: -0.03em;
    color: var(--cui-text-primary);
  }
  .u072-head small {
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }
  .u072-clear {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 28px;
    padding: 0 8px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-tag);
    background: transparent;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .u072-clear:hover {
      color: var(--cui-text-primary);
      border-color: var(--cui-line-strong);
      background: var(--cui-surface-hover);
    }
  }

  .u072-body {
    position: relative;
    flex: 1;
    min-height: 180px;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    display: flex;
    flex-direction: column;
  }

  .u072-list {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .u072-it {
    display: grid;
    grid-template-rows: 1fr;
    transition:
      grid-template-rows 0.45s var(--cui-ease-out) 0.12s,
      margin 0.45s var(--cui-ease-out) 0.12s;
    margin-bottom: 8px;
  }
  .u072-it > div {
    min-height: 0;
    overflow: hidden;
  }
  .u072-it.gone {
    grid-template-rows: 0fr;
    margin-bottom: 0;
  }

  .u072-a {
    position: relative;
    display: flex;
    gap: 12px;
    padding: 12px 10px 12px 14px;
    border-radius: var(--cui-radius-card);
    background: color-mix(in srgb, var(--c) 10%, var(--cui-surface-2));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c) 24%, transparent);
    transition:
      transform 0.4s var(--cui-ease-out),
      opacity 0.3s;
  }
  .u072-a::before {
    content: '';
    position: absolute;
    left: 0;
    top: 12px;
    bottom: 12px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--c);
  }
  .u072-it.gone .u072-a {
    transform: translateX(40px);
    opacity: 0;
  }

  .u072-ic {
    width: 28px;
    height: 28px;
    flex: none;
    border-radius: 9px;
    display: grid;
    place-items: center;
    background: var(--c);
    color: var(--cui-on-primary);
  }
  .u072-tx {
    flex: 1;
    min-width: 0;
  }
  .u072-tx-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }
  .u072-tx-title {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }
  .u072-status {
    display: inline-flex;
    align-items: center;
    padding: 1px 6px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--c) 18%, transparent);
    border: 1px solid color-mix(in srgb, var(--c) 38%, transparent);
    font: 700 10px/1.3 var(--cui-font-mono);
    text-transform: uppercase;
    letter-spacing: 0.03em;
    color: var(--c);
    white-space: nowrap;
  }
  .u072-act {
    text-decoration: none;
  }
  .u072-act-link {
    color: var(--cui-text-secondary);
  }
  .u072-tx b {
    display: block;
    font-size: var(--cui-text-sm);
    font-weight: 700;
    letter-spacing: -0.015em;
    color: var(--cui-text-primary);
  }
  .u072-time {
    flex: none;
    font: 500 10.5px/1 var(--cui-font-mono);
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }
  .u072-tx p {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }

  .u072-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    margin-top: 8px;
  }
  .u072-act,
  .u072-more {
    border: 0;
    padding: 0;
    background: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--c);
    cursor: pointer;
  }
  @media (hover: hover) {
    .u072-act:hover,
    .u072-more:hover {
      text-decoration: underline;
    }
  }
  .u072-more :global(svg) {
    transition: transform 0.35s var(--cui-ease-spring);
  }
  .u072-more[aria-expanded='true'] :global(svg) {
    transform: rotate(180deg);
  }

  .u072-log {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.4s var(--cui-ease-out);
  }
  .u072-log.on {
    grid-template-rows: 1fr;
  }
  .u072-log > div {
    min-height: 0;
    overflow: hidden;
  }
  .u072-log code {
    display: block;
    margin-top: 8px;
    padding: 8px 10px;
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-line);
    font: 500 11px/1.55 var(--cui-font-mono);
    color: var(--cui-text-secondary);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .u072-x {
    width: 28px;
    height: 28px;
    flex: none;
    margin: -2px -2px 0 0;
    border: 0;
    padding: 0;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: none;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    transition:
      background-color 0.2s,
      color 0.2s,
      transform 0.3s var(--cui-ease-spring);
  }
  @media (hover: hover) {
    .u072-x:hover {
      background: color-mix(in srgb, var(--c) 16%, transparent);
      color: var(--cui-text-primary);
    }
  }
  .u072-x:active {
    transform: scale(0.85);
  }
  .u072-x:focus-visible,
  .u072-more:focus-visible,
  .u072-act:focus-visible,
  .u072-again:focus-visible,
  .u072-clear:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 2px;
  }

  .u072-calm {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    flex: 1;
    gap: 10px;
    padding: 24px 12px;
    text-align: center;
    opacity: 0;
    transform: translateY(10px);
    pointer-events: none;
    transition:
      opacity 0.4s 0.3s,
      transform 0.5s var(--cui-ease-spring) 0.3s;
  }
  .u072.is-clear .u072-calm {
    opacity: 1;
    transform: none;
    pointer-events: auto;
  }
  .u072:not(.is-clear) .u072-calm {
    display: none;
  }
  .u072-calm i {
    width: 52px;
    height: 52px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--cui-success) 15%, transparent);
    color: var(--cui-success);
  }
  .u072-calm b {
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .u072-calm p {
    margin: 0;
    max-width: 240px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    line-height: 1.5;
  }
  .u072-again {
    height: 38px;
    padding: 0 16px;
    border: 1px solid var(--cui-line-strong);
    border-radius: 999px;
    background: var(--cui-surface-2);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-primary);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .u072-again:hover {
      border-color: var(--cui-border-accent-hover);
      background: var(--cui-surface-3);
    }
  }

  @media (max-width: 1120px) {
    .notif-trigger {
      padding: 0 var(--cui-space-xs);
      gap: var(--cui-space-xxs);
    }
    .notif-count {
      font-size: var(--cui-text-xs);
    }
  }

  @media (max-width: 767px) {
    .u072 {
      inset: calc(
          var(--cui-mobile-header-height) + env(safe-area-inset-top, 0px) + var(--cui-space-xs)
        )
        var(--cui-space-xs) auto var(--cui-space-xs);
      width: auto;
      max-height: calc(
        100dvh - var(--cui-mobile-header-height) - var(--cui-mobile-bottom-nav-height) - 24px
      );
    }
  }

  @media (pointer: coarse) {
    .u072-clear,
    .u072-x {
      min-width: var(--cui-touch-min);
      min-height: var(--cui-touch-min);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u072-it,
    .u072-a,
    .u072-log,
    .u072-calm,
    .u072-more :global(svg),
    .u072-x {
      transition: none !important;
    }
  }
</style>
