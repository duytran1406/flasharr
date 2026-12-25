<!-- Lucian UX/UI Prompt #454 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#454 -->
<script lang="ts">
  export type PrepStepState = 'wait' | 'run' | 'done' | 'warn' | 'error';
  export type PrepStepTone = 'default' | 'mint' | 'warn' | 'danger';

  export interface PrepStepItem {
    id: string;
    label: string;
    state: PrepStepState;
    result?: string;
    detail?: string;
    tone?: PrepStepTone;
  }

  interface Props {
    steps: PrepStepItem[];
    done?: boolean;
    failed?: boolean;
    workingLabel?: string;
    doneLabel?: string;
    failedLabel?: string;
    elapsedSeconds?: number;
    canRetry?: boolean;
    retryLabel?: string;
    onRetry?: () => void;
    ariaLabel?: string;
    selectedStepId?: string | null;
    onSelectStep?: (stepId: string) => void;
    compact?: boolean;
  }

  let {
    steps,
    done = false,
    failed = false,
    workingLabel = 'Preparing automatically',
    doneLabel = 'Ready for review',
    failedLabel = 'Preparation interrupted',
    elapsedSeconds = 0,
    canRetry = false,
    retryLabel = 'Retry preparation',
    onRetry,
    ariaLabel = 'Automatic dubbing preparation steps',
    selectedStepId = null,
    onSelectStep,
    compact = false,
  }: Props = $props();

  let listEl = $state<HTMLOListElement | null>(null);
  let retryBtnEl = $state<HTMLButtonElement | null>(null);

  const progressRatio = $derived.by(() => {
    const denom = Math.max(1, steps.length - 1);
    let furthest = 0;
    for (let i = 0; i < steps.length; i += 1) {
      if (
        steps[i].state === 'run' ||
        steps[i].state === 'done' ||
        steps[i].state === 'warn' ||
        steps[i].state === 'error'
      ) {
        furthest = i;
      }
    }
    return Number((furthest / denom).toFixed(3));
  });

  const liveAnnouncement = $derived.by(() => {
    if (failed) {
      const errStep = steps.find((s) => s.state === 'error');
      return errStep ? `${errStep.label}: failed` : failedLabel;
    }
    if (done) return doneLabel;
    const running = steps.find((s) => s.state === 'run');
    if (running) return `${running.label} in progress`;
    const lastDone = [...steps].reverse().find((s) => s.state === 'done');
    if (lastDone) return `${lastDone.label} complete`;
    return '';
  });

  function handleRetryClick() {
    if (!canRetry || (!done && !failed) || !onRetry) return;
    const hadFocus = document.activeElement === retryBtnEl;
    onRetry();
    if (hadFocus && listEl) {
      listEl.tabIndex = -1;
      listEl.focus({ preventScroll: true });
    }
  }
</script>

<div class="ux u454" class:is-done={done} class:is-fail={failed} class:is-compact={compact}>
  <div class="u454-c">
    <i class="u454-tr" aria-hidden="true" style={`--u454-count: ${Math.max(1, steps.length)};`}>
      <i style={`--u454-p: ${progressRatio};`}></i>
    </i>
    <ol class="u454-l" aria-label={ariaLabel} bind:this={listEl}>
      {#each steps as s (s.id)}
        {@const isSelected = selectedStepId === s.id}
        <li
          class="u454-s"
          class:is-selected={isSelected}
          data-s={s.state}
          aria-current={s.state === 'run' || s.state === 'warn' ? 'step' : undefined}
        >
          {#if onSelectStep}
            <button
              type="button"
              class="u454-btn"
              class:is-selected={isSelected}
              onclick={() => onSelectStep(s.id)}
            >
              <span class="u454-ic" aria-hidden="true">
                <i class="u454-d"></i>
                <i class="u454-sp"></i>
                <span class="u454-ck">
                  <svg viewBox="0 0 24 24"><path d="m6 12.5 4 4 8-9" /></svg>
                </span>
                <span class="u454-wn">
                  <svg viewBox="0 0 24 24"><path d="M12 7v6m0 4h.01" /></svg>
                </span>
                <span class="u454-er">
                  <svg viewBox="0 0 24 24"><path d="M12 7v6m0 4h.01" /></svg>
                </span>
              </span>
              <span class="u454-t" title={s.detail || s.label}>{s.label}</span>
              {#if s.result || (s.state === 'run' && s.detail)}
                <span
                  class="u454-m"
                  class:is-visible={s.state === 'run' ||
                    s.state === 'done' ||
                    s.state === 'warn' ||
                    s.state === 'error'}
                >
                  <span
                    class:p={s.tone === 'mint'}
                    class:w={s.tone === 'warn' || s.state === 'warn'}
                    class:n={s.tone === 'danger' || s.state === 'error'}
                  >
                    {s.result || s.detail}
                  </span>
                </span>
              {/if}
            </button>
          {:else}
            <span class="u454-ic" aria-hidden="true">
              <i class="u454-d"></i>
              <i class="u454-sp"></i>
              <span class="u454-ck">
                <svg viewBox="0 0 24 24"><path d="m6 12.5 4 4 8-9" /></svg>
              </span>
              <span class="u454-wn">
                <svg viewBox="0 0 24 24"><path d="M12 7v6m0 4h.01" /></svg>
              </span>
              <span class="u454-er">
                <svg viewBox="0 0 24 24"><path d="M12 7v6m0 4h.01" /></svg>
              </span>
            </span>
            <span class="u454-t" title={s.detail || s.label}>{s.label}</span>
            {#if s.result || (s.state === 'run' && s.detail)}
              <span
                class="u454-m"
                class:is-visible={s.state === 'run' ||
                  s.state === 'done' ||
                  s.state === 'warn' ||
                  s.state === 'error'}
              >
                <span
                  class:p={s.tone === 'mint'}
                  class:w={s.tone === 'warn' || s.state === 'warn'}
                  class:n={s.tone === 'danger' || s.state === 'error'}
                >
                  {s.result || s.detail}
                </span>
              </span>
            {/if}
          {/if}
        </li>
      {/each}
    </ol>
    <div class="u454-f">
      <span class="u454-fi" aria-hidden="true">
        <i class="u454-pu"></i>
        <svg class="u454-ok" viewBox="0 0 24 24">
          <circle cx="12" cy="12" r="9.2" />
          <path d="m8 12.3 2.8 2.8L16.2 9.6" />
        </svg>
        <svg class="u454-bad" viewBox="0 0 24 24">
          <circle cx="12" cy="12" r="9.2" />
          <path d="M12 8v5m0 3.2h.01" />
        </svg>
      </span>
      <span class="u454-fx">
        <span class="u454-fw" aria-hidden={done || failed ? 'true' : undefined}>
          <b>{workingLabel}</b>
          <small class="u454-el">{elapsedSeconds}s</small>
        </span>
        <span class="u454-fd" aria-hidden={!done && !failed ? 'true' : undefined}>
          <b class:bad-label={failed}>{failed ? failedLabel : doneLabel}</b>
          <small class="u454-tot">· {elapsedSeconds}s</small>
        </span>
      </span>
      {#if canRetry && onRetry}
        <button
          bind:this={retryBtnEl}
          type="button"
          class="u454-re"
          aria-label={retryLabel}
          title={retryLabel}
          tabindex={done || failed ? 0 : -1}
          onclick={handleRetryClick}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3" />
            <path d="M4.5 4.5v3.8h3.8" />
          </svg>
        </button>
      {/if}
    </div>
  </div>
  <p class="u454-live" role="status" aria-live="polite">{liveAnnouncement}</p>
</div>

<style>
  .u454 {
    position: relative;
    width: 100%;
    display: grid;
    place-items: center;
  }

  .u454-c {
    position: relative;
    width: 100%;
    max-width: 560px;
    margin: 0 auto;
    padding: 9px 0 0;
    border-radius: var(--cui-radius-card);
    border: 1px solid var(--cui-glass-border);
    background: var(--ux-surface-2);
    box-shadow: var(--cui-shadow-glass);
  }

  .u454-l {
    position: relative;
    margin: 0;
    padding: 0 16px;
    list-style: none;
  }

  .u454-tr {
    position: absolute;
    left: 25.75px;
    top: 28px;
    width: 1.5px;
    height: calc((var(--u454-count, 5) - 1) * 38px);
    border-radius: 2px;
    background: var(--ux-line-2);
    overflow: hidden;
  }

  .u454-tr i {
    position: absolute;
    inset: 0;
    background: var(--ux-mint);
    transform-origin: 50% 0;
    transform: scaleY(var(--u454-p, 0));
    transition: transform 0.6s cubic-bezier(0.5, 0, 0.2, 1);
  }

  .u454 .u454-l:focus {
    outline: none;
  }

  .u454-s {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 38px;
    height: 38px;
  }

  .u454-ic {
    position: relative;
    flex: none;
    width: 21px;
    height: 21px;
    border-radius: 50%;
    background: var(--ux-surface-2);
  }

  .u454-ic > * {
    position: absolute;
    left: 50%;
    top: 50%;
    border-radius: 50%;
    transition:
      opacity 0.25s var(--ux-ease),
      transform 0.5s cubic-bezier(0.34, 1.7, 0.5, 1);
  }

  .u454-d {
    width: 9px;
    height: 9px;
    margin: -4.5px;
    box-shadow: inset 0 0 0 1.5px var(--ux-ink-3);
    opacity: 0.7;
  }

  .u454-sp {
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

  .u454-ck {
    width: 21px;
    height: 21px;
    margin: -10.5px;
    display: grid;
    place-items: center;
    background: var(--ux-mint);
    color: var(--ux-page);
    opacity: 0;
    transform: scale(0.3);
  }

  .u454-ck svg {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u454-ck path {
    stroke-dasharray: 18;
    stroke-dashoffset: 18;
    transition: stroke-dashoffset 0.35s var(--ux-ease) 0.12s;
  }

  .u454-er {
    width: 21px;
    height: 21px;
    margin: -10.5px;
    display: grid;
    place-items: center;
    background: var(--ux-danger);
    color: var(--ux-page);
    opacity: 0;
    transform: scale(0.3);
  }

  .u454-er svg {
    width: 13px;
    height: 13px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u454-s[data-s='run'] .u454-d,
  .u454-s[data-s='done'] .u454-d,
  .u454-s[data-s='warn'] .u454-d,
  .u454-s[data-s='error'] .u454-d {
    opacity: 0;
    transform: scale(0.3);
  }

  .u454-wn {
    width: 21px;
    height: 21px;
    margin: -10.5px;
    display: grid;
    place-items: center;
    background: var(--cui-warning);
    color: var(--cui-surface-0);
    opacity: 0;
    transform: scale(0.3);
  }

  .u454-wn svg {
    width: 13px;
    height: 13px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u454-s[data-s='warn'] .u454-wn {
    opacity: 1;
    transform: none;
  }

  .u454-s[data-s='warn'] .u454-t {
    color: var(--cui-warning);
  }

  .u454-btn {
    display: flex;
    align-items: center;
    gap: 12px;
    width: calc(100% + 16px);
    height: 36px;
    margin: 0 -8px;
    padding: 0 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: background-color 140ms var(--ux-ease);
  }

  @media (hover: hover) {
    .u454-btn:hover {
      background: var(--cui-surface-hover);
    }
  }

  .u454-btn.is-selected {
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }

  .u454-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .u454.is-compact .u454-c {
    max-width: none;
  }

  .u454.is-compact .u454-l {
    padding: 0 12px;
  }

  .u454.is-compact .u454-tr {
    left: 21.75px;
  }

  .u454-s[data-s='run'] .u454-sp {
    opacity: 1;
    transform: none;
  }

  .u454-s[data-s='done'] .u454-ck {
    opacity: 1;
    transform: none;
  }

  .u454-s[data-s='done'] .u454-ck path {
    stroke-dashoffset: 0;
  }

  .u454-s[data-s='error'] .u454-er {
    opacity: 1;
    transform: none;
  }

  .u454-t {
    flex: 1;
    min-width: 0;
    font-size: 13.5px;
    font-weight: 500;
    color: var(--ux-ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: color 0.35s var(--ux-ease);
  }

  .u454-s[data-s='run'] .u454-t {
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

  .u454-s[data-s='done'] .u454-t {
    color: var(--ux-ink);
  }

  .u454-s[data-s='error'] .u454-t {
    color: var(--ux-danger);
  }

  .u454-m {
    flex: none;
    max-width: 46%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--ux-ink-3);
    opacity: 0;
    transform: translateX(6px);
    transition:
      opacity 0.3s var(--ux-ease),
      transform 0.5s cubic-bezier(0.3, 1.5, 0.5, 1);
  }

  .u454-m.is-visible,
  .u454-s[data-s='done'] .u454-m,
  .u454-s[data-s='error'] .u454-m {
    opacity: 1;
    transform: none;
    transition-delay: 0.15s;
  }

  .u454-m .p {
    color: var(--ux-mint);
  }

  .u454-m .w {
    color: var(--ux-warn);
  }

  .u454-m .n {
    color: var(--ux-danger);
  }

  .u454-f {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 48px;
    margin-top: 7px;
    padding: 0 10px 0 16px;
    border-top: 1px solid var(--ux-line);
  }

  .u454-fi {
    position: relative;
    flex: none;
    width: 21px;
    height: 21px;
  }

  .u454-fi > * {
    position: absolute;
    inset: 0;
    margin: auto;
    transition:
      opacity 0.25s var(--ux-ease),
      transform 0.5s cubic-bezier(0.34, 1.7, 0.5, 1);
  }

  .u454-pu {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ux-accent);
    box-shadow: 0 0 0 0 var(--ux-accent-soft);
    animation: u454-pulse 1.4s ease-out infinite;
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

  .u454-ok,
  .u454-bad {
    width: 21px;
    height: 21px;
    fill: none;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    opacity: 0;
    transform: scale(0.4) rotate(-30deg);
  }

  .u454-ok {
    stroke: var(--ux-mint);
  }

  .u454-bad {
    stroke: var(--ux-danger);
  }

  .u454-fx {
    flex: 1;
    min-width: 0;
    display: grid;
    font-size: 13.5px;
  }

  .u454-fx > span {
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

  .u454-fx b {
    font-weight: 600;
  }

  .u454-fx b.bad-label {
    color: var(--ux-danger);
  }

  .u454-fx small {
    font-size: 12.5px;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }

  .u454-fw b {
    font-weight: 500;
    color: var(--ux-ink-2);
  }

  .u454-fd {
    opacity: 0;
    transform: translateY(8px);
    filter: blur(3px);
  }

  .u454-re {
    flex: none;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    border-radius: 9px;
    display: grid;
    place-items: center;
    background: none;
    color: var(--ux-ink-3);
    cursor: pointer;
    opacity: 0;
    transform: scale(0.6) rotate(-90deg);
    visibility: hidden;
    transition:
      opacity 0.25s var(--ux-ease),
      transform 0.5s cubic-bezier(0.34, 1.6, 0.5, 1),
      background-color 0.15s,
      color 0.15s,
      visibility 0s linear 0.5s;
  }

  .u454-re:hover {
    background: var(--ux-surface-3);
    color: var(--ux-ink);
  }

  .u454-re svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.1;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.5s var(--ux-ease);
  }

  .u454-re:active svg {
    transform: rotate(-120deg);
  }

  .u454 .u454-re:focus-visible {
    outline: 2px solid var(--ux-accent);
    outline-offset: 1px;
  }

  .u454.is-done .u454-pu,
  .u454.is-fail .u454-pu {
    opacity: 0;
    transform: scale(0);
  }

  .u454.is-done .u454-ok {
    opacity: 1;
    transform: none;
  }

  .u454.is-fail .u454-bad {
    opacity: 1;
    transform: none;
  }

  .u454.is-done .u454-fw,
  .u454.is-fail .u454-fw {
    opacity: 0;
    transform: translateY(-8px);
    filter: blur(3px);
  }

  .u454.is-done .u454-fd,
  .u454.is-fail .u454-fd {
    opacity: 1;
    transform: none;
    filter: none;
  }

  .u454.is-done .u454-re,
  .u454.is-fail .u454-re {
    opacity: 1;
    transform: none;
    visibility: visible;
    transition-delay: 0.2s, 0.2s, 0s, 0s, 0s;
  }

  .u454-live {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  @media (max-width: 480px) {
    .u454-l {
      padding: 0 12px;
    }

    .u454-tr {
      left: 22px;
    }

    .u454-t {
      font-size: 13px;
    }

    .u454-m {
      max-width: 38%;
      font-size: 11px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u454,
    .u454 *,
    .u454 *::before,
    .u454 *::after {
      animation-duration: 0.001ms !important;
      animation-iteration-count: 1 !important;
      transition-duration: 0.001ms !important;
      scroll-behavior: auto !important;
    }
  }
</style>
