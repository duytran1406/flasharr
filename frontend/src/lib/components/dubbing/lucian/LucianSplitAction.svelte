<!-- Lucian UX/UI Prompt #010 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#010 -->
<script lang="ts">
  import { onMount } from 'svelte';

  export interface LucianSplitActionOption {
    id: string;
    label: string;
    subtitle?: string;
    busyLabel?: string;
    doneLabel?: string;
    iconGradient?: string;
    iconPath?: string;
  }

  interface Props {
    options: LucianSplitActionOption[];
    selectedId?: string;
    state?: 'idle' | 'busy' | 'done';
    disabled?: boolean;
    menuAriaLabel?: string;
    caretAriaLabel?: string;
    onselect?: (optionId: string) => void;
    onrun?: (optionId: string) => void;
  }

  let {
    options,
    selectedId = $bindable(''),
    state: btnState = $bindable<'idle' | 'busy' | 'done'>('idle'),
    disabled = false,
    menuAriaLabel = 'Action options',
    caretAriaLabel = 'Choose action',
    onselect,
    onrun,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let caretEl: HTMLButtonElement | undefined = $state();
  let optEls: Array<HTMLButtonElement | undefined> = $state([]);
  let open = $state(false);
  let focusTimer: ReturnType<typeof setTimeout> | null = null;

  let current = $derived(
    options.find((o) => o.id === selectedId) ?? options[0]
  );

  let currentLabel = $derived(
    btnState === 'busy'
      ? (current?.busyLabel ?? current?.label ?? '')
      : btnState === 'done'
        ? (current?.doneLabel ?? current?.label ?? '')
        : (current?.label ?? '')
  );

  function setOpen(next: boolean, focusCurrent = false) {
    open = next;
    if (next && focusCurrent) {
      if (focusTimer) clearTimeout(focusTimer);
      focusTimer = setTimeout(() => {
        const idx = Math.max(
          0,
          options.findIndex((o) => o.id === current?.id)
        );
        optEls[idx]?.focus({ preventScroll: true });
      }, 30);
    }
  }

  function handleSelect(opt: LucianSplitActionOption) {
    selectedId = opt.id;
    onselect?.(opt.id);
    setOpen(false);
    caretEl?.focus({ preventScroll: true });
  }

  function handleOptKeydown(e: KeyboardEvent, i: number) {
    const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (d) {
      e.preventDefault();
      optEls[(i + d + options.length) % options.length]?.focus();
    }
  }

  function handleRun() {
    if (disabled || btnState !== 'idle' || !current) return;
    setOpen(false);
    onrun?.(current.id);
  }

  onMount(() => {
    if (!selectedId && options[0]) selectedId = options[0].id;
    const onPointerDown = (e: PointerEvent) => {
      if (open && root && !root.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeydown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && open) {
        e.preventDefault();
        setOpen(false);
        caretEl?.focus({ preventScroll: true });
      }
    };
    document.addEventListener('pointerdown', onPointerDown);
    root?.addEventListener('keydown', onKeydown);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
      root?.removeEventListener('keydown', onKeydown);
      if (focusTimer) clearTimeout(focusTimer);
    };
  });
</script>

<div
  bind:this={root}
  class="ux u010"
  data-state={btnState}
  data-open={open ? '1' : '0'}
>
  <div class="u010-grp">
    <button
      class="u010-main"
      type="button"
      {disabled}
      onclick={handleRun}
    >
      <span class="u010-ic" aria-hidden="true">
        <svg class="u010-go" viewBox="0 0 24 24">
          <path d={current?.iconPath ?? 'M13 3L5 13.5h6L10 21l8-10.5h-6z'} />
        </svg>
        <svg class="u010-spin" viewBox="0 0 24 24">
          <path d="M12 4a8 8 0 1 0 8 8" />
        </svg>
        <svg class="u010-ok" viewBox="0 0 24 24">
          <path d="M5.5 12.5l4.2 4.2L18.5 8" />
        </svg>
      </span>
      <span class="u010-labs">
        <span class="u010-lab">{currentLabel}</span>
      </span>
      <span class="u010-bar" aria-hidden="true"></span>
    </button>
    {#if options.length > 1}
      <span class="u010-div" aria-hidden="true"></span>
      <button
        bind:this={caretEl}
        class="u010-caret"
        type="button"
        {disabled}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={caretAriaLabel}
        onclick={() => setOpen(!open, true)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M6.5 9.5l5.5 5.5 5.5-5.5" />
        </svg>
      </button>
    {/if}
  </div>

  {#if options.length > 1}
    <ul class="u010-menu" role="menu" aria-label={menuAriaLabel}>
      {#each options as opt, i (opt.id)}
        {@const isChecked = opt.id === current?.id}
        <li role="none">
          <button
            bind:this={optEls[i]}
            class="u010-opt"
            type="button"
            role="menuitemradio"
            aria-checked={isChecked}
            tabindex={open ? 0 : -1}
            onclick={() => handleSelect(opt)}
            onkeydown={(e) => handleOptKeydown(e, i)}
          >
            <span
              class="u010-oi"
              style:background={opt.iconGradient ?? 'var(--ux-grad)'}
              aria-hidden="true"
            >
              <svg viewBox="0 0 24 24">
                <path d={opt.iconPath ?? 'M13 3L5 13.5h6L10 21l8-10.5h-6z'} />
              </svg>
            </span>
            <span class="u010-opt-txt">
              <b>{opt.label}</b>
              {#if opt.subtitle}<small>{opt.subtitle}</small>{/if}
            </span>
            <span class="u010-chk" aria-hidden="true">
              <svg viewBox="0 0 12 12"><path d="M2.5 6.2l2.2 2.2L9.5 3.6" /></svg>
            </span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <span class="u010-live" aria-live="polite">{currentLabel}</span>
</div>

<style>
  :global(.u010) {
    position: relative;
    display: inline-flex;
    max-width: 100%;
    z-index: 20;
  }
  :global(.u010-grp) {
    display: flex;
    max-width: 100%;
    height: 48px;
    border-radius: 15px;
    background: var(--ux-accent);
    color: var(--ux-accent-ink);
    box-shadow: 0 14px 28px -16px color-mix(in srgb, var(--ux-accent) 70%, transparent);
    transition: background-color 0.5s var(--ux-ease);
  }
  :global(.u010-main) {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    height: 100%;
    padding: 0 16px 0 12px;
    border: 0;
    border-radius: 15px 0 0 15px;
    background: none;
    color: inherit;
    overflow: hidden;
    transition: transform 0.45s var(--ux-spring);
  }
  :global(.u010-main:only-child) {
    border-radius: 15px;
  }
  :global(.u010-main:active:not(:disabled)) {
    transform: scale(0.97);
  }
  :global(.u010-main:disabled),
  :global(.u010-caret:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }
  :global(.u010-main:focus-visible),
  :global(.u010-caret:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 3px;
  }
  :global(.u010-ic) {
    position: relative;
    width: 26px;
    height: 26px;
    flex: none;
    border-radius: 8px;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--ux-accent-ink) 16%, transparent);
    color: var(--ux-accent-ink);
  }
  :global(.u010-ic svg) {
    width: 15px;
    height: 15px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition:
      opacity 0.3s var(--ux-ease),
      transform 0.5s var(--ux-spring);
  }
  :global(.u010-ic .u010-spin),
  :global(.u010-ic .u010-ok) {
    position: absolute;
    opacity: 0;
    transform: scale(0.4);
  }
  :global(.u010-spin) {
    animation: u010-rot 0.9s linear infinite;
  }
  @keyframes u010-rot {
    to {
      rotate: 360deg;
    }
  }
  :global(.u010-labs) {
    position: relative;
    min-width: 0;
    overflow: hidden;
    text-align: left;
  }
  :global(.u010-labs span) {
    display: block;
    font-size: 13.5px;
    font-weight: 720;
    line-height: 20px;
    letter-spacing: -0.015em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  :global(.u010-bar) {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 3px;
    width: 100%;
    background: color-mix(in srgb, var(--ux-accent-ink) 55%, transparent);
    transform-origin: 0 50%;
    transform: scaleX(0);
    opacity: 0;
  }
  :global(.u010[data-state='busy'] .u010-bar) {
    opacity: 1;
    animation: u010-fill 1.5s cubic-bezier(0.4, 0.1, 0.3, 1) forwards;
  }
  @keyframes u010-fill {
    to {
      transform: scaleX(1);
    }
  }
  :global(.u010[data-state='busy'] .u010-main) {
    cursor: progress;
  }
  :global(.u010[data-state='busy'] .u010-ic .u010-go) {
    opacity: 0;
    transform: translate(6px, -6px) scale(0.6);
  }
  :global(.u010[data-state='busy'] .u010-ic .u010-spin) {
    opacity: 1;
    transform: none;
  }
  :global(.u010[data-state='done'] .u010-grp) {
    background: var(--ux-mint);
  }
  :global(.u010[data-state='done'] .u010-ic .u010-go) {
    opacity: 0;
  }
  :global(.u010[data-state='done'] .u010-ic .u010-ok) {
    opacity: 1;
    transform: none;
  }
  :global(.u010-div) {
    width: 1px;
    margin: 10px 0;
    background: color-mix(in srgb, var(--ux-accent-ink) 24%, transparent);
  }
  :global(.u010-caret) {
    width: 44px;
    height: 100%;
    flex: none;
    border: 0;
    border-radius: 0 15px 15px 0;
    background: none;
    color: inherit;
    display: grid;
    place-items: center;
    transition: background-color 0.3s var(--ux-ease);
  }
  :global(.u010-caret:hover:not(:disabled)) {
    background: color-mix(in srgb, var(--ux-accent-ink) 12%, transparent);
  }
  :global(.u010-caret svg) {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.5s var(--ux-spring);
  }
  :global(.u010[data-open='1'] .u010-caret svg) {
    transform: rotate(180deg);
  }
  :global(.u010-menu) {
    position: absolute;
    right: 0;
    bottom: calc(100% + 8px);
    width: min(300px, calc(100vw - 32px));
    margin: 0;
    padding: 6px;
    list-style: none;
    border-radius: 16px;
    background: var(--ux-surface-2);
    box-shadow:
      0 0 0 1px var(--ux-line-2),
      0 24px 48px -20px var(--ux-shadow-strong);
    transform-origin: 90% 100%;
    opacity: 0;
    transform: translateY(10px) scale(0.94);
    pointer-events: none;
    visibility: hidden;
    transition:
      opacity 0.2s var(--ux-ease),
      transform 0.45s var(--ux-spring),
      visibility 0s linear 0.45s;
  }
  :global(.u010[data-open='1'] .u010-menu) {
    opacity: 1;
    transform: none;
    pointer-events: auto;
    visibility: visible;
    transition:
      opacity 0.25s var(--ux-ease),
      transform 0.5s var(--ux-spring);
  }
  :global(.u010-opt) {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 10px;
    border: 0;
    border-radius: 12px;
    background: none;
    text-align: left;
    color: var(--ux-ink);
    transition: background-color 0.2s var(--ux-ease);
  }
  :global(.u010-opt:hover),
  :global(.u010-opt:focus-visible) {
    background: var(--ux-surface-3);
    outline: none;
  }
  :global(.u010-oi) {
    width: 34px;
    height: 34px;
    flex: none;
    border-radius: 10px;
    display: grid;
    place-items: center;
    color: var(--ux-accent-ink);
  }
  :global(.u010-oi svg) {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u010-opt-txt) {
    flex: 1;
    min-width: 0;
  }
  :global(.u010-opt b) {
    display: block;
    font-size: 13px;
    font-weight: 700;
  }
  :global(.u010-opt small) {
    display: block;
    margin-top: 2px;
    font-size: 11.5px;
    color: var(--ux-ink-3);
  }
  :global(.u010-chk) {
    margin-left: auto;
    width: 18px;
    height: 18px;
    flex: none;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--ux-accent);
    color: var(--ux-accent-ink);
    transform: scale(0);
    transition: transform 0.45s var(--ux-spring);
  }
  :global(.u010-chk svg) {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u010-opt[aria-checked='true'] .u010-chk) {
    transform: none;
  }
  :global(.u010-live) {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
