<!-- Lucian UX/UI Prompt #455 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#455 -->
<script lang="ts">
  import LucianSelect, { type LucianSelectOption } from '$lib/components/ui/LucianSelect.svelte';

  interface Props {
    mode?: 'approval' | 'recovery';
    title: string;
    subtitle?: string;
    detail?: string;
    status?: 'ask' | 'run' | 'ok' | 'no';
    busy?: boolean;
    pillText?: string;
    // Approval mode props
    allowLabel?: string;
    denyLabel?: string;
    reviewLabel?: string;
    rememberLabel?: string;
    remember?: boolean;
    voiceOptions?: LucianSelectOption[];
    selectedVoiceId?: string;
    onVoiceChange?: (voiceId: string) => void;
    onallow?: (remember: boolean) => void;
    ondeny?: () => void;
    onreview?: () => void;
    // Recovery mode props
    checkpointPills?: Array<{ key: string; label: string }>;
    restartOptions?: LucianSelectOption[];
    restartStep?: string;
    onRestartStepChange?: (step: string) => void;
    primaryRecoveryLabel?: string;
    primaryRecoveryHint?: string;
    onPrimaryRecovery?: () => void;
    onResumeSelected?: (step: string) => void;
  }

  let {
    mode = 'approval',
    title,
    subtitle = '',
    detail = '',
    status = 'ask',
    busy = false,
    pillText = '',
    allowLabel = 'Approve with Recommended Fallback',
    denyLabel = 'Keep Original for UNKNOWN',
    reviewLabel,
    rememberLabel,
    remember = $bindable(false),
    voiceOptions = [],
    selectedVoiceId = $bindable(''),
    onVoiceChange,
    onallow,
    ondeny,
    onreview,
    checkpointPills = [],
    restartOptions = [],
    restartStep = $bindable('auto'),
    onRestartStepChange,
    primaryRecoveryLabel = 'Resume',
    primaryRecoveryHint = '',
    onPrimaryRecovery,
    onResumeSelected,
  }: Props = $props();

  const uid = $props.id();
</script>

<div class="ux u455" class:is-recovery={mode === 'recovery'}>
  <div class="u455-c" data-s={status} role="group" aria-label={title}>
    {#if status === 'ask'}
      <div class="u455-full">
        <div class="u455-hd">
          <span class="u455-tl" aria-hidden="true">
            {#if mode === 'recovery'}
              <svg viewBox="0 0 24 24">
                <path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3" />
                <path d="M4.5 4.5v3.8h3.8" />
              </svg>
            {:else}
              <svg viewBox="0 0 24 24">
                <path d="m6.5 8 4 4-4 4M12.5 16.5h5" />
              </svg>
            {/if}
          </span>
          <span class="u455-tt">
            <b>{title}</b>
            {#if subtitle}<small>{subtitle}</small>{/if}
          </span>
        </div>

        {#if detail}
          <div class="u455-cd">
            <span aria-hidden="true">!</span>
            <code>{detail}</code>
          </div>
        {/if}

        {#if mode === 'recovery'}
          {#if checkpointPills.length > 0}
            <div class="u455-ckps" aria-label="Preserved checkpoints">
              <span class="u455-ckps-label">Kept checkpoints:</span>
              {#each checkpointPills as ckp (ckp.key)}
                <span class="u455-ckp-pill">{ckp.label} ✓</span>
              {/each}
            </div>
          {/if}

          {#if primaryRecoveryHint}
            <p class="u455-hint">{primaryRecoveryHint}</p>
          {/if}

          <div class="u455-controls">
            {#if restartOptions.length > 0}
              <div class="u455-select-wrap">
                <label class="u455-select-label" for="{uid}-restart">Restart from step</label>
                <LucianSelect
                  id="{uid}-restart"
                  ariaLabel="Restart from step"
                  options={restartOptions}
                  bind:value={restartStep}
                  disabled={busy}
                  onchange={(v) => onRestartStepChange?.(v)}
                />
              </div>
            {/if}
          </div>

          <div class="u455-ft">
            {#if onResumeSelected}
              <button
                type="button"
                class="u455-b u455-no"
                disabled={busy}
                onclick={() => onResumeSelected?.(restartStep)}
              >
                Resume Selected
              </button>
            {/if}
            {#if onPrimaryRecovery}
              <button
                type="button"
                class="u455-b u455-ok"
                disabled={busy}
                onclick={() => onPrimaryRecovery?.()}
              >
                {primaryRecoveryLabel}
              </button>
            {/if}
          </div>
        {:else}
          {#if voiceOptions.length > 0}
            <div class="u455-controls">
              <div class="u455-select-wrap">
                <label class="u455-select-label" for="{uid}-voice">Fallback voice</label>
                <LucianSelect
                  id="{uid}-voice"
                  ariaLabel="Fallback voice"
                  options={voiceOptions}
                  bind:value={selectedVoiceId}
                  disabled={busy}
                  onchange={(v) => onVoiceChange?.(v)}
                />
              </div>
            </div>
          {/if}

          <div class="u455-ft">
            {#if rememberLabel}
              <label class="u455-al">
                <input type="checkbox" class="u455-cb" bind:checked={remember} />
                <span class="u455-bx" aria-hidden="true">
                  <svg viewBox="0 0 24 24"><path d="m6 12.5 4 4 8-9" /></svg>
                </span>
                {rememberLabel}
              </label>
            {/if}
            {#if onreview && reviewLabel}
              <button type="button" class="u455-b u455-ghost" disabled={busy} onclick={() => onreview?.()}>
                {reviewLabel}
              </button>
            {/if}
            {#if ondeny}
              <button type="button" class="u455-b u455-no" disabled={busy} onclick={() => ondeny?.()}>
                {denyLabel}
              </button>
            {/if}
            {#if onallow}
              <button
                type="button"
                class="u455-b u455-ok"
                disabled={busy}
                onclick={() => onallow?.(remember)}
              >
                {allowLabel}
              </button>
            {/if}
          </div>
        {/if}
      </div>
    {:else}
      <p class="u455-line" role="status">
        <span class="u455-li" aria-hidden="true">
          <i class="u455-sp"></i>
          <span class="u455-ck">
            <svg viewBox="0 0 24 24"><path d="m6 12.5 4 4 8-9" /></svg>
          </span>
          <span class="u455-xx">
            <svg viewBox="0 0 24 24"><path d="M7 7l10 10M17 7 7 17" /></svg>
          </span>
        </span>
        <code class="u455-lc">{detail || title}</code>
        <span class="u455-lt">
          {pillText || (status === 'run' ? 'Running...' : status === 'ok' ? 'Done' : 'Dismissed')}
        </span>
        {#if remember && status !== 'no' && rememberLabel}
          <span class="u455-tag">{rememberLabel}</span>
        {/if}
      </p>
    {/if}
  </div>
</div>

<style>
  :global(.u455) {
    position: relative;
    width: 100%;
    max-width: 100%;
    flex: none;
  }
  :global(.u455-c) {
    position: relative;
    width: 100%;
    overflow: visible;
    background: color-mix(in srgb, var(--ux-warn) 7%, var(--ux-surface-2));
    border: 1px solid color-mix(in srgb, var(--ux-warn) 45%, var(--ux-line-2));
    transition: border-color 0.25s var(--ux-ease), background-color 0.25s var(--ux-ease);
  }
  :global(.u455.is-recovery .u455-c) {
    background: color-mix(in srgb, var(--ux-danger) 7%, var(--ux-surface-2));
    border-color: color-mix(in srgb, var(--ux-danger) 45%, var(--ux-line-2));
  }
  :global(.u455-c:not([data-s='ask'])) {
    overflow: hidden;
  }
  :global(.u455-full) {
    padding: 13px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  :global(.u455-hd) {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }
  :global(.u455-tl) {
    flex: none;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--ux-warn) 18%, var(--ux-surface));
    color: var(--ux-warn);
  }
  :global(.u455.is-recovery .u455-tl) {
    background: color-mix(in srgb, var(--ux-danger) 18%, var(--ux-surface));
    color: var(--ux-danger);
  }
  :global(.u455-tl svg) {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u455-tt) {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  :global(.u455-tt b) {
    font-size: 13.5px;
    font-weight: 700;
    letter-spacing: -0.015em;
    color: var(--ux-ink);
  }
  :global(.u455-tt small) {
    font-size: 12px;
    color: var(--ux-ink-2);
  }
  :global(.u455-cd) {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 34px;
    padding: 6px 10px;
    background: color-mix(in srgb, var(--ux-page) 70%, transparent);
    border: 1px solid var(--ux-line);
    font-family: var(--cui-font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-size: 11.5px;
  }
  :global(.u455-cd span) {
    color: var(--ux-warn);
    font-weight: 800;
  }
  :global(.u455.is-recovery .u455-cd span) {
    color: var(--ux-danger);
  }
  :global(.u455-cd code) {
    font: inherit;
    color: var(--ux-ink-2);
    word-break: break-word;
  }
  :global(.u455-ckps) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  :global(.u455-ckps-label) {
    font-size: 11px;
    font-weight: 700;
    color: var(--ux-ink-3);
  }
  :global(.u455-ckp-pill) {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 7px;
    border: 1px solid color-mix(in srgb, var(--ux-mint) 42%, transparent);
    background: color-mix(in srgb, var(--ux-mint) 14%, transparent);
    color: var(--ux-mint);
    font-size: 10.5px;
    font-weight: 700;
  }
  :global(.u455-hint) {
    margin: 0;
    font-size: 11.5px;
    color: var(--ux-ink-2);
  }
  :global(.u455-controls) {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px;
  }
  :global(.u455-select-wrap) {
    flex: 1 1 220px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  :global(.u455-select-label) {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--ux-ink-3);
  }
  :global(.u455-ft) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding-top: 2px;
  }
  :global(.u455-al) {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    margin-right: auto;
    font-size: 12px;
    font-weight: 550;
    color: var(--ux-ink-2);
    cursor: pointer;
    user-select: none;
  }
  :global(.u455-cb) {
    position: absolute;
    opacity: 0;
    width: 16px;
    height: 16px;
    margin: 0;
    pointer-events: none;
  }
  :global(.u455-bx) {
    flex: none;
    width: 16px;
    height: 16px;
    display: grid;
    place-items: center;
    border: 1.5px solid var(--ux-line-2);
    color: var(--ux-accent-ink);
    transition: background-color 0.2s var(--ux-ease), border-color 0.2s var(--ux-ease);
  }
  :global(.u455-bx svg) {
    width: 11px;
    height: 11px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u455-bx path) {
    stroke-dasharray: 16;
    stroke-dashoffset: 16;
    transition: stroke-dashoffset 0.25s var(--ux-ease);
  }
  :global(.u455-cb:checked + .u455-bx) {
    background: var(--ux-accent);
    border-color: var(--ux-accent);
  }
  :global(.u455-cb:checked + .u455-bx path) {
    stroke-dashoffset: 0;
  }
  :global(.u455-cb:focus-visible + .u455-bx) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
  :global(.u455-b) {
    height: 32px;
    padding: 0 13px;
    border: 1px solid transparent;
    font-size: 12.5px;
    font-weight: 650;
    white-space: nowrap;
    transition: background-color 0.15s, border-color 0.15s, opacity 0.15s;
  }
  :global(.u455-b:disabled) {
    opacity: 0.55;
    cursor: not-allowed;
  }
  :global(.u455-b:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
  :global(.u455-ghost) {
    background: none;
    color: var(--ux-ink-2);
    border-color: var(--ux-line);
  }
  :global(.u455-ghost:hover:not(:disabled)) {
    background: var(--ux-surface-3);
    color: var(--ux-ink);
  }
  :global(.u455-no) {
    background: var(--ux-surface-3);
    color: var(--ux-ink);
    border-color: var(--ux-line-2);
  }
  :global(.u455-no:hover:not(:disabled)) {
    background: color-mix(in srgb, var(--ux-ink) 12%, var(--ux-surface-3));
  }
  :global(.u455-ok) {
    background: var(--ux-accent);
    color: var(--ux-accent-ink);
    border-color: var(--ux-accent);
  }
  :global(.u455-ok:hover:not(:disabled)) {
    background: color-mix(in srgb, var(--ux-accent) 88%, var(--ux-ink));
  }
  :global(.u455-line) {
    height: 44px;
    margin: 0;
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 0 14px;
    white-space: nowrap;
  }
  :global(.u455-li) {
    position: relative;
    flex: none;
    width: 18px;
    height: 18px;
  }
  :global(.u455-li > *) {
    position: absolute;
    inset: 0;
    margin: auto;
    border-radius: 50%;
    opacity: 0;
    transform: scale(0.4);
    transition: opacity 0.2s var(--ux-ease), transform 0.3s var(--ux-ease);
  }
  :global(.u455-sp) {
    width: 16px;
    height: 16px;
    border: 2px solid var(--ux-accent-soft);
    border-top-color: var(--ux-accent);
    animation: u455-spin 0.7s linear infinite;
  }
  @keyframes u455-spin {
    to {
      rotate: 360deg;
    }
  }
  :global(.u455-ck),
  :global(.u455-xx) {
    width: 18px;
    height: 18px;
    display: grid;
    place-items: center;
  }
  :global(.u455-ck) {
    background: var(--ux-mint);
    color: var(--ux-page);
  }
  :global(.u455-xx) {
    background: var(--ux-surface-3);
    color: var(--ux-ink-2);
  }
  :global(.u455-li svg) {
    width: 11px;
    height: 11px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u455-c[data-s='run'] .u455-sp),
  :global(.u455-c[data-s='ok'] .u455-ck),
  :global(.u455-c[data-s='no'] .u455-xx) {
    opacity: 1;
    transform: none;
  }
  :global(.u455-lc) {
    font-family: var(--cui-font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-size: 12px;
    color: var(--ux-ink);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  :global(.u455-lt) {
    font-size: 12px;
    color: var(--ux-ink-2);
  }
  :global(.u455-tag) {
    height: 19px;
    padding: 0 7px;
    display: inline-flex;
    align-items: center;
    font-size: 10.5px;
    font-weight: 700;
    color: var(--ux-accent);
    background: var(--ux-accent-soft);
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u455-sp) {
      animation: none !important;
    }
  }
</style>
