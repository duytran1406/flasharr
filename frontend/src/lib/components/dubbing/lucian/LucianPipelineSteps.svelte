<!-- Lucian UX/UI Prompt #454 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#454 -->
<!-- Lucian UX/UI Prompt #453 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#453 -->
<script lang="ts">
  export interface LucianPipelineSubtask {
    name: string;
    val: string;
    state?: string;
  }

  export interface LucianPipelineLogLine {
    id: string;
    timeLabel: string;
    deltaLabel?: string;
    message: string;
    tone?: string;
  }

  export interface LucianPipelineStep {
    id: string;
    label: string;
    status: 'wait' | 'run' | 'done' | 'error' | 'held';
    meta?: string;
    summary?: string;
    metric?: string;
    cached?: boolean;
    resumeStep?: string | null;
    canInlineResume?: boolean;
    selected?: boolean;
    eventCount?: number;
    actionLabel?: string;
    actionDisabled?: boolean;
    subtasks?: ReadonlyArray<LucianPipelineSubtask>;
    logs?: ReadonlyArray<LucianPipelineLogLine>;
    expanded?: boolean;
    isActiveRunning?: boolean;
  }

  interface Props {
    steps: LucianPipelineStep[];
    ariaLabel?: string;
    footerWorkingText?: string;
    footerDoneText?: string;
    footerMeta?: string;
    busy?: boolean;
    treeMode?: boolean;
    onaction?: (stepId: string) => void;
    onSelectStep?: (stepId: string) => void;
    onToggleStep?: (stepId: string, nextOpen: boolean) => void;
    onResumeStep?: (resumeStep: string) => void;
    onRefresh?: () => void;
    onretry?: () => void;
  }

  let {
    steps,
    ariaLabel = 'Pipeline steps',
    footerWorkingText = 'Working',
    footerDoneText = 'Done',
    footerMeta = '',
    busy = false,
    treeMode = false,
    onaction,
    onSelectStep,
    onToggleStep,
    onResumeStep,
    onRefresh,
    onretry,
  }: Props = $props();

  const uid = $props.id();

  let doneCount = $derived(steps.filter((s) => s.status === 'done').length);
  let activeIdx = $derived.by(() => {
    const running = steps.findIndex(
      (s) => s.status === 'run' || s.status === 'held' || s.status === 'error',
    );
    if (running >= 0) return running;
    return Math.max(0, Math.min(steps.length - 1, doneCount - 1));
  });
  let allDone = $derived(steps.length > 0 && doneCount === steps.length);
  let hasError = $derived(steps.some((s) => s.status === 'error'));
  let hasWarn = $derived(!hasError && steps.some((s) => s.status === 'held'));
  let progressFrac = $derived(steps.length > 1 ? activeIdx / (steps.length - 1) : 1);

  let rowEls: Array<HTMLButtonElement | null> = [];

  function handleStepKeydown(event: KeyboardEvent, index: number, step: LucianPipelineStep) {
    if (treeMode && event.key === 'Escape' && step.expanded) {
      event.preventDefault();
      event.stopPropagation();
      onToggleStep?.(step.id, false);
      rowEls[index]?.focus({ preventScroll: true });
      return;
    }
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      const next = Math.min(steps.length - 1, index + 1);
      rowEls[next]?.focus();
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      const prev = Math.max(0, index - 1);
      rowEls[prev]?.focus();
    } else if (event.key === 'Home') {
      event.preventDefault();
      rowEls[0]?.focus();
    } else if (event.key === 'End') {
      event.preventDefault();
      rowEls[steps.length - 1]?.focus();
    }
  }

  function handleDrawerKeydown(event: KeyboardEvent, index: number, step: LucianPipelineStep) {
    if (event.key === 'Escape' && step.expanded) {
      event.preventDefault();
      event.stopPropagation();
      onToggleStep?.(step.id, false);
      rowEls[index]?.focus({ preventScroll: true });
    }
  }

  function stepHasContent(step: LucianPipelineStep): boolean {
    return (
      (step.logs?.length ?? 0) > 0 ||
      (step.subtasks?.length ?? 0) > 0 ||
      step.status === 'run' ||
      step.status === 'error' ||
      step.status === 'held'
    );
  }

  function preserveLogScroll(
    node: HTMLElement,
    params: { count: number; open: boolean; active: boolean },
  ) {
    let nearBottom = true;
    let wasOpen = params.open;

    const onScroll = () => {
      nearBottom = node.scrollHeight - node.scrollTop - node.clientHeight < 28;
    };
    node.addEventListener('scroll', onScroll, { passive: true });

    if (params.open && params.count > 0) {
      node.scrollTop = node.scrollHeight;
    }

    return {
      update(next: { count: number; open: boolean; active: boolean }) {
        const justOpened = next.open && !wasOpen;
        wasOpen = next.open;
        if (next.open && (justOpened || nearBottom || next.active)) {
          node.scrollTop = node.scrollHeight;
        }
      },
      destroy() {
        node.removeEventListener('scroll', onScroll);
      },
    };
  }
</script>

<div
  class="ux u454"
  class:u454-tree={treeMode}
  class:is-done={allDone}
  class:is-error={hasError}
  class:is-fail={hasError}
  class:is-warn={hasWarn}
>
  <div class="u454-c">
    {#if !treeMode}
      <i class="u454-tr" aria-hidden="true" style:--u454-p={progressFrac.toFixed(3)}>
        <i></i>
      </i>
    {/if}

    <ol class="u454-l" aria-label={ariaLabel}>
      {#each steps as step, i (step.id)}
        {#if treeMode}
          {@const isOpen = Boolean(step.expanded)}
          {@const isEmpty = !stepHasContent(step)}
          {@const metricText = step.metric ?? step.meta ?? ''}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <li
            class="u454-s"
            class:is-selected={step.selected}
            class:is-open={isOpen}
            class:is-empty={isEmpty}
            data-s={step.status}
            aria-current={step.status === 'run' ? 'step' : undefined}
            onkeydown={(e) => handleDrawerKeydown(e, i, step)}
          >
            <div class="u454-head">
              <button
                type="button"
                class="u454-s-hit"
                bind:this={rowEls[i]}
                aria-expanded={isOpen ? 'true' : 'false'}
                aria-controls="{uid}-pn-{step.id}"
                onclick={() => {
                  const nextOpen = !isOpen;
                  onToggleStep?.(step.id, nextOpen);
                  if (nextOpen) onSelectStep?.(step.id);
                }}
                onkeydown={(e) => handleStepKeydown(e, i, step)}
              >
                <span class="u454-ic" aria-hidden="true">
                  <i class="u454-d"></i>
                  <i class="u454-sp"></i>
                  <span class="u454-ck">
                    <svg viewBox="0 0 24 24"><path d="m6 12.5 4 4 8-9" /></svg>
                  </span>
                  <span class="u454-err">
                    <svg viewBox="0 0 24 24"><path d="M7.5 7.5l9 9M16.5 7.5l-9 9" /></svg>
                  </span>
                  <i class="u454-warn-ring"></i>
                </span>
                <span class="u454-t">{step.label}</span>
                {#if step.cached}
                  <span class="u454-cache-pill" title="Checkpoint saved on disk">Cached ✓</span>
                {/if}
                {#if step.summary}
                  <span class="u454-sum">{step.summary}</span>
                {/if}
                {#if metricText}
                  <span class="u454-m">{metricText}</span>
                {/if}
                <svg class="u453-cv" viewBox="0 0 24 24" aria-hidden="true">
                  <path d="m9.5 6 6 6-6 6" />
                </svg>
              </button>

              {#if step.canInlineResume && step.resumeStep && onResumeStep}
                <button
                  type="button"
                  class="u454-resume-btn"
                  disabled={busy}
                  aria-label={`Resume from ${step.resumeStep}`}
                  onclick={(e) => {
                    e.stopPropagation();
                    onResumeStep?.(step.resumeStep!);
                  }}
                >
                  ↻ Resume
                </button>
              {/if}
            </div>

            <div class="u453-pn" id="{uid}-pn-{step.id}" aria-hidden={!isOpen}>
              <div class="u453-in">
                <div class="u454-drawer">
                  {#if step.subtasks && step.subtasks.length > 0}
                    <div class="u453-subgrid">
                      {#each step.subtasks as st (st.name)}
                        <span class="u453-subchip">
                          {st.name}: <b>{st.val}</b>
                        </span>
                      {/each}
                    </div>
                  {/if}

                  <div
                    class="u454-log-scroll"
                    use:preserveLogScroll={{
                      count: step.logs?.length ?? 0,
                      open: isOpen,
                      active: Boolean(step.isActiveRunning),
                    }}
                  >
                    {#if step.logs && step.logs.length > 0}
                      {#each step.logs as ev, li (ev.id)}
                        <p
                          class="u453-ln"
                          class:is-latest={Boolean(step.isActiveRunning) && li === step.logs.length - 1}
                          class:is-danger={ev.tone === 'danger'}
                          class:is-warning={ev.tone === 'warning'}
                        >
                          <time>{ev.timeLabel}</time>
                          <span class="dl">{ev.deltaLabel ?? ''}</span>
                          <span class="msg">{ev.message}</span>
                        </p>
                      {/each}
                    {:else if step.status === 'run'}
                      <p class="u453-ln">
                        <time>...</time>
                        <span class="dl"></span>
                        <span class="msg">Waiting for live worker event...</span>
                      </p>
                    {:else if step.cached}
                      <p class="u453-ln">
                        <time>--</time>
                        <span class="dl"></span>
                        <span class="msg">Reused from saved checkpoint on disk.</span>
                      </p>
                    {:else}
                      <p class="u453-ln">
                        <time>--</time>
                        <span class="dl"></span>
                        <span class="msg">No step logs recorded.</span>
                      </p>
                    {/if}
                  </div>
                </div>
              </div>
            </div>
          </li>
        {:else}
          <li
            class="u454-s"
            class:is-selected={step.selected}
            data-s={step.status}
            aria-current={step.status === 'run' ? 'step' : undefined}
          >
            <button
              type="button"
              class="u454-row-btn"
              bind:this={rowEls[i]}
              aria-pressed={step.selected ? 'true' : 'false'}
              onclick={() => onSelectStep?.(step.id)}
              onkeydown={(e) => handleStepKeydown(e, i, step)}
            >
              <span class="u454-ic" aria-hidden="true">
                <i class="u454-d"></i>
                <i class="u454-sp"></i>
                <span class="u454-ck">
                  <svg viewBox="0 0 24 24"><path d="m6 12.5 4 4 8-9" /></svg>
                </span>
              </span>
              <span class="u454-t">{step.label}</span>
            </button>

            <span class="u454-right">
              {#if step.cached}
                <span class="u454-cached" title="Checkpoint saved on disk">Cached ✓</span>
              {/if}
              {#if step.canInlineResume && step.resumeStep && onResumeStep}
                <button
                  type="button"
                  class="u454-resume"
                  disabled={busy}
                  aria-label={`Resume from ${step.resumeStep}`}
                  onclick={(e) => {
                    e.stopPropagation();
                    onResumeStep?.(step.resumeStep!);
                  }}
                >
                  ↻ Resume
                </button>
              {:else if step.actionLabel && (step.status === 'wait' || step.status === 'held')}
                <button
                  type="button"
                  class="u454-act"
                  disabled={step.actionDisabled}
                  onclick={() => onaction?.(step.id)}
                >
                  {step.actionLabel}
                </button>
              {:else if step.meta && !step.cached}
                <span class="u454-m">{step.meta}</span>
              {/if}
            </span>
          </li>
        {/if}
      {/each}
    </ol>

    <div class="u454-f">
      <span class="u454-fi" aria-hidden="true">
        <i class="u454-pu"></i>
        <svg class="u454-ok" viewBox="0 0 24 24">
          <circle cx="12" cy="12" r="9.2" />
          <path d="m8 12.3 2.8 2.8L16.2 9.6" />
        </svg>
      </span>
      <span class="u454-fx">
        <span class="u454-fw">
          <b>{footerWorkingText}</b>
          {#if footerMeta}<small>{footerMeta}</small>{/if}
        </span>
        <span class="u454-fd">
          <b>{footerDoneText}</b>
          {#if footerMeta}<small>{footerMeta}</small>{/if}
        </span>
      </span>
      {#if onRefresh}
        <button
          type="button"
          class="u454-re"
          aria-label="Refresh job status"
          title="Refresh"
          onclick={onRefresh}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3" />
            <path d="M4.5 4.5v3.8h3.8" />
          </svg>
        </button>
      {:else if onretry && allDone}
        <button type="button" class="u454-re" aria-label="Run again" onclick={onretry}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3" />
            <path d="M4.5 4.5v3.8h3.8" />
          </svg>
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  :global(.u454) {
    position: relative;
    width: 100%;
    max-width: 100%;
    display: block;
  }
  :global(.u454-c) {
    position: relative;
    width: 100%;
    padding: 8px 0 0;
    border: 1px solid var(--ux-line-2);
    background: var(--ux-surface-2);
  }
  :global(.u454-l) {
    position: relative;
    margin: 0;
    padding: 0 8px;
    list-style: none;
  }
  :global(.u454-tr) {
    position: absolute;
    left: 24px;
    top: 26px;
    bottom: 62px;
    width: 1.5px;
    border-radius: 2px;
    background: var(--ux-line-2);
    overflow: hidden;
    pointer-events: none;
  }
  :global(.u454-tr i) {
    position: absolute;
    inset: 0;
    background: var(--ux-mint);
    transform-origin: 50% 0;
    transform: scaleY(var(--u454-p, 0));
    transition: transform 0.6s cubic-bezier(0.5, 0, 0.2, 1);
  }
  :global(.u454-s) {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-height: 36px;
    padding: 2px 6px 2px 0;
    border: 1px solid transparent;
    transition: background-color 0.15s, border-color 0.15s;
  }
  :global(.u454-s.is-selected) {
    background: var(--ux-accent-soft);
    border-color: color-mix(in srgb, var(--ux-accent) 45%, transparent);
  }
  :global(.u454-row-btn) {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 32px;
    padding: 2px 6px;
    border: 0;
    background: none;
    color: inherit;
    text-align: left;
  }
  :global(.u454-row-btn:focus-visible),
  :global(.u454-s-hit:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: -1px;
  }
  :global(.u454-ic) {
    position: relative;
    z-index: 1;
    flex: none;
    width: 21px;
    height: 21px;
    border-radius: 50%;
    background: var(--ux-surface-2);
  }
  :global(.u454-s.is-selected .u454-ic) {
    background: color-mix(in srgb, var(--ux-accent) 14%, var(--ux-surface-2));
  }
  :global(.u454-ic > *) {
    position: absolute;
    left: 50%;
    top: 50%;
    border-radius: 50%;
    transition:
      opacity 0.25s var(--ux-ease),
      transform 0.5s cubic-bezier(0.34, 1.7, 0.5, 1);
  }
  :global(.u454-d) {
    width: 9px;
    height: 9px;
    margin: -4.5px;
    box-shadow: inset 0 0 0 1.5px var(--ux-ink-3);
    opacity: 0.7;
  }
  :global(.u454-s[data-s='held'] .u454-d) {
    background: var(--ux-warn);
    box-shadow: none;
    opacity: 1;
  }
  :global(.u454-s[data-s='error'] .u454-d) {
    background: var(--ux-danger);
    box-shadow: none;
    opacity: 1;
  }
  :global(.u454-sp) {
    width: 17px;
    height: 17px;
    margin: -8.5px;
    border: 2px solid var(--ux-accent-soft);
    border-top-color: var(--ux-accent);
    opacity: 0;
    transform: scale(0.4);
    animation: u454-spin 0.7s linear infinite;
  }
  @keyframes u454-spin {
    to {
      rotate: 360deg;
    }
  }
  :global(.u454-ck),
  :global(.u454-err) {
    width: 21px;
    height: 21px;
    margin: -10.5px;
    display: grid;
    place-items: center;
    color: var(--ux-page);
    opacity: 0;
    transform: scale(0.3);
  }
  :global(.u454-ck) {
    background: var(--ux-mint);
  }
  :global(.u454-err) {
    background: var(--ux-danger);
  }
  :global(.u454-ck svg),
  :global(.u454-err svg) {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u454-ck path) {
    stroke-dasharray: 18;
    stroke-dashoffset: 18;
    transition: stroke-dashoffset 0.35s var(--ux-ease) 0.12s;
  }
  :global(.u454-warn-ring) {
    width: 17px;
    height: 17px;
    margin: -8.5px;
    border: 2px solid var(--ux-warn);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--ux-warn) 18%, transparent);
    opacity: 0;
    transform: scale(0.4);
  }
  :global(.u454-s[data-s='run'] .u454-d),
  :global(.u454-s[data-s='done'] .u454-d),
  :global(.u454-tree .u454-s[data-s='error'] .u454-d),
  :global(.u454-tree .u454-s[data-s='held'] .u454-d) {
    opacity: 0;
    transform: scale(0.3);
  }
  :global(.u454-s[data-s='run'] .u454-sp),
  :global(.u454-s[data-s='done'] .u454-ck),
  :global(.u454-tree .u454-s[data-s='error'] .u454-err),
  :global(.u454-tree .u454-s[data-s='held'] .u454-warn-ring) {
    opacity: 1;
    transform: none;
  }
  :global(.u454-s[data-s='done'] .u454-ck path) {
    stroke-dashoffset: 0;
  }
  :global(.u454-t) {
    flex: 1;
    min-width: 0;
    font-size: 13px;
    font-weight: 550;
    color: var(--ux-ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: color 0.35s var(--ux-ease);
  }
  :global(.u454-s[data-s='run'] .u454-t) {
    color: var(--ux-ink-3);
    background: linear-gradient(
      100deg,
      var(--ux-ink-3) 0 36%,
      var(--ux-ink) 50%,
      var(--ux-ink-3) 64% 100%
    );
    background-size: 280% 100%;
    background-position: 100% 0;
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
    animation: u454-sh 1.5s cubic-bezier(0.45, 0, 0.55, 1) infinite;
  }
  @keyframes u454-sh {
    to {
      background-position: 0 0;
    }
  }
  :global(.u454-s[data-s='done'] .u454-t) {
    color: var(--ux-ink);
  }
  :global(.u454-s[data-s='held'] .u454-t) {
    color: var(--ux-warn);
    font-weight: 650;
  }
  :global(.u454-s[data-s='error'] .u454-t) {
    color: var(--ux-danger);
    font-weight: 650;
  }
  :global(.u454-right) {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  :global(.u454-cached),
  :global(.u454-cache-pill) {
    flex: none;
    display: inline-flex;
    align-items: center;
    height: 18px;
    padding: 0 6px;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, var(--ux-mint) 36%, transparent);
    background: color-mix(in srgb, var(--ux-mint) 14%, transparent);
    color: var(--ux-mint);
    font-size: 9.5px;
    font-weight: 650;
    letter-spacing: 0.02em;
    white-space: nowrap;
  }
  :global(.u454-resume),
  :global(.u454-resume-btn),
  :global(.u454-act) {
    flex: none;
    height: 22px;
    padding: 0 7px;
    border: 1px solid color-mix(in srgb, var(--ux-accent) 48%, transparent);
    background: var(--ux-accent-soft);
    color: var(--ux-accent);
    font-size: 10.5px;
    font-weight: 650;
    white-space: nowrap;
    transition: background-color 0.15s, color 0.15s;
  }
  :global(.u454-resume:hover:not(:disabled)),
  :global(.u454-resume-btn:hover:not(:disabled)),
  :global(.u454-act:hover:not(:disabled)) {
    background: var(--ux-accent);
    color: var(--ux-accent-ink);
  }
  :global(.u454-resume:disabled),
  :global(.u454-resume-btn:disabled),
  :global(.u454-act:disabled) {
    opacity: 0.5;
    cursor: not-allowed;
  }
  :global(.u454-m) {
    flex: none;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--ux-ink-3);
    white-space: nowrap;
  }

  /* Unified #454 + #453 inline tree with per-node vertical rail */
  :global(.u454-tree .u454-l) {
    padding: 4px 14px 2px;
  }
  :global(.u454-tree .u454-s) {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    height: auto;
    min-height: 38px;
    gap: 0;
    padding: 2px 8px;
    margin: 0 -8px;
    border: 0;
    cursor: default;
  }
  :global(.u454-tree .u454-s:not(:last-child)::before) {
    content: '';
    position: absolute;
    left: 17.75px;
    top: 30px;
    bottom: -10px;
    width: 1.5px;
    border-radius: 2px;
    background: var(--ux-line-2);
    pointer-events: none;
    transition: background-color 0.35s var(--ux-ease);
  }
  :global(.u454-tree .u454-s[data-s='done']:not(:last-child)::before) {
    background: var(--ux-mint);
  }
  :global(.u454-tree .u454-s[data-s='run']:not(:last-child)::before) {
    background: linear-gradient(180deg, var(--ux-accent), var(--ux-line-2));
  }
  :global(.u454-tree .u454-s[data-s='error']:not(:last-child)::before) {
    background: linear-gradient(180deg, var(--ux-danger), var(--ux-line-2));
  }
  :global(.u454-tree .u454-head) {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 36px;
  }
  :global(.u454-tree .u454-s-hit) {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 34px;
    padding: 2px 4px;
    margin: 0 -4px;
    border: 0;
    background: none;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  :global(.u454-tree .u454-sum) {
    flex: none;
    font-size: 11px;
    font-weight: 500;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  :global(.u454-tree .u453-cv) {
    flex: none;
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    opacity: 0.65;
    transition: transform 0.38s cubic-bezier(0.3, 1.5, 0.5, 1), opacity 0.2s;
  }
  :global(.u454-tree .u454-s.is-empty .u453-cv) {
    opacity: 0.2;
  }
  :global(.u454-tree .u454-s.is-open .u453-cv) {
    transform: rotate(90deg);
    opacity: 0.95;
  }
  :global(.u454-tree .u453-pn) {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.38s cubic-bezier(0.3, 0.9, 0.3, 1);
  }
  :global(.u454-tree .u454-s.is-open > .u453-pn) {
    grid-template-rows: 1fr;
  }
  :global(.u454-tree .u453-in) {
    min-height: 0;
    overflow: hidden;
  }
  :global(.u454-tree .u454-drawer) {
    margin: 2px 2px 10px 30px;
    padding: 8px 11px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--ux-page) 55%, var(--ux-surface-2));
    border: 1px solid var(--ux-line);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  :global(.u454-tree .u454-s[data-s='run'] .u454-drawer) {
    border-color: color-mix(in srgb, var(--ux-accent) 36%, transparent);
  }
  :global(.u454-tree .u454-s[data-s='error'] .u454-drawer) {
    border-color: color-mix(in srgb, var(--ux-danger) 40%, transparent);
  }
  :global(.u454-tree .u454-s[data-s='held'] .u454-drawer) {
    border-color: color-mix(in srgb, var(--ux-warn) 40%, transparent);
  }
  :global(.u454-tree .u453-subgrid) {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  :global(.u454-tree .u453-subchip) {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 7px;
    background: var(--ux-surface-3);
    color: var(--ux-ink-2);
    font-variant-numeric: tabular-nums;
  }
  :global(.u454-tree .u453-subchip b) {
    color: var(--ux-ink);
    font-weight: 600;
  }
  :global(.u454-tree .u454-log-scroll) {
    max-height: 210px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding-right: 4px;
  }
  :global(.u454-tree .u453-ln) {
    margin: 0;
    display: grid;
    grid-template-columns: 54px 50px minmax(0, 1fr);
    gap: 8px;
    font-size: 11.5px;
    line-height: 18px;
    color: var(--ux-ink-2);
    align-items: baseline;
  }
  :global(.u454-tree .u453-ln time) {
    font-family: var(--cui-font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-size: 10.5px;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }
  :global(.u454-tree .u453-ln .dl) {
    font-family: var(--cui-font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-size: 10px;
    color: var(--ux-ink-3);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  :global(.u454-tree .u453-ln .msg) {
    color: var(--ux-ink);
    overflow-wrap: break-word;
  }
  :global(.u454-tree .u453-ln.is-latest .msg) {
    color: var(--ux-accent);
    font-weight: 560;
  }
  :global(.u454-tree .u453-ln.is-danger .msg) {
    color: var(--ux-danger);
  }
  :global(.u454-tree .u453-ln.is-warning .msg) {
    color: var(--ux-warn);
  }
  :global(.u454-tree .u454-s.is-selected) {
    background: color-mix(in srgb, var(--ux-accent-soft) 55%, transparent);
    border-color: transparent;
  }
  :global(.u454-tree .u454-s:hover) {
    background: color-mix(in srgb, var(--ux-surface-3) 65%, transparent);
  }
  :global(.u454-tree .u454-s.is-open) {
    background: color-mix(in srgb, var(--ux-surface-3) 42%, transparent);
  }

  :global(.u454-f) {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 44px;
    margin-top: 6px;
    padding: 0 10px 0 16px;
    border-top: 1px solid var(--ux-line);
  }
  :global(.u454-fi) {
    position: relative;
    flex: none;
    width: 20px;
    height: 20px;
  }
  :global(.u454-fi > *) {
    position: absolute;
    inset: 0;
    margin: auto;
    transition:
      opacity 0.25s var(--ux-ease),
      transform 0.5s cubic-bezier(0.34, 1.7, 0.5, 1);
  }
  :global(.u454-pu) {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ux-accent);
    box-shadow: 0 0 0 0 var(--ux-accent-soft);
    animation: u454-pulse 1.4s ease-out infinite;
  }
  :global(.u454.is-error .u454-pu),
  :global(.u454.is-fail .u454-pu) {
    background: var(--ux-danger);
    animation: none;
  }
  :global(.u454.is-warn .u454-pu) {
    background: var(--ux-warn);
    animation: none;
  }
  @keyframes u454-pulse {
    0% {
      box-shadow: 0 0 0 0 var(--ux-accent-soft);
    }
    70% {
      box-shadow: 0 0 0 7px transparent;
    }
    100% {
      box-shadow: 0 0 0 0 transparent;
    }
  }
  :global(.u454-ok) {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: var(--ux-mint);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    opacity: 0;
    transform: scale(0.4) rotate(-30deg);
  }
  :global(.u454-fx) {
    flex: 1;
    min-width: 0;
    display: grid;
    font-size: 12.5px;
  }
  :global(.u454-fx > span) {
    grid-area: 1 / 1;
    display: flex;
    align-items: baseline;
    gap: 6px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition:
      opacity 0.3s var(--ux-ease),
      transform 0.45s var(--ux-ease),
      filter 0.3s var(--ux-ease);
  }
  :global(.u454-fx b) {
    font-weight: 650;
  }
  :global(.u454-fx small) {
    font-size: 11.5px;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }
  :global(.u454-fw b) {
    font-weight: 600;
    color: var(--ux-ink-2);
  }
  :global(.u454-fd) {
    opacity: 0;
    transform: translateY(8px);
    filter: blur(3px);
  }
  :global(.u454-re) {
    flex: none;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    display: grid;
    place-items: center;
    background: none;
    color: var(--ux-ink-3);
  }
  :global(.u454-re:hover) {
    background: var(--ux-surface-3);
    color: var(--ux-ink);
  }
  :global(.u454-re svg) {
    width: 15px;
    height: 15px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.1;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u454.is-done .u454-pu) {
    opacity: 0;
    transform: scale(0);
  }
  :global(.u454.is-done .u454-ok) {
    opacity: 1;
    transform: none;
  }
  :global(.u454.is-done .u454-fw) {
    opacity: 0;
    transform: translateY(-8px);
    filter: blur(3px);
  }
  :global(.u454.is-done .u454-fd) {
    opacity: 1;
    transform: none;
    filter: none;
  }
  @media (max-width: 640px) {
    :global(.u454-tree .u454-sum) {
      display: none;
    }
    :global(.u454-tree .u454-drawer) {
      margin-left: 16px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u454-sp),
    :global(.u454-pu),
    :global(.u454-s[data-s='run'] .u454-t) {
      animation: none !important;
    }
    :global(.u454-s[data-s='run'] .u454-t) {
      -webkit-text-fill-color: var(--ux-ink);
      color: var(--ux-ink);
    }
  }
</style>
