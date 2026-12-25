<!-- Lucian UX/UI Prompt #019 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#019 -->
<script lang="ts" module>
  export type FilterPillVariant = 'toggle' | 'chip' | 'dropdown';
</script>

<script lang="ts">
  interface Props {
    label: string;
    variant?: FilterPillVariant;
    selected?: boolean;
    expanded?: boolean;
    count?: number;
    removable?: boolean;
    disabled?: boolean;
    title?: string;
    onClick?: (e: MouseEvent) => void;
    onClear?: () => void;
    class?: string;
  }

  let {
    label,
    variant = 'toggle',
    selected = false,
    expanded = false,
    count,
    removable = false,
    disabled = false,
    title,
    onClick,
    onClear,
    class: cls = '',
  }: Props = $props();

  const isDropdown = $derived(variant === 'dropdown');
</script>

<span class="cui-pill-wrap {cls}">
  <button
    type="button"
    class="cui-pill cui-pill--{variant}"
    class:is-selected={selected}
    class:has-clear={removable && selected && onClear}
    aria-pressed={isDropdown ? undefined : selected}
    aria-haspopup={isDropdown ? 'listbox' : undefined}
    aria-expanded={isDropdown ? expanded : undefined}
    {disabled}
    {title}
    onclick={onClick}
  >
    <span class="cui-pill-label">{label}</span>
    {#if count !== undefined && count > 0}
      <span class="cui-pill-count">{count}</span>
    {/if}
    {#if isDropdown}
      <svg
        class="cui-pill-chevron"
        class:is-open={expanded}
        width="12"
        height="12"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2.2"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="m6 9 6 6 6-6" />
      </svg>
    {/if}
  </button>
  {#if removable && selected && onClear}
    <button
      type="button"
      class="cui-pill-clear"
      aria-label="Clear {label}"
      {disabled}
      onclick={() => onClear?.()}
    >
      <svg
        width="12"
        height="12"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2.2"
        stroke-linecap="round"
        aria-hidden="true"
      >
        <path d="M18 6 6 18M6 6l12 12" />
      </svg>
    </button>
  {/if}
</span>

<style>
  .cui-pill-wrap {
    display: inline-flex;
    align-items: stretch;
  }

  .cui-pill {
    --pill-edge: var(--cui-control-border);
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    min-height: 36px;
    padding: 0 var(--cui-space-sm);
    border: 1px solid var(--pill-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--pill-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--pill-edge) 0 5.5px, transparent 5.8px),
      var(--cui-control-bg);
    background-origin: border-box;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      box-shadow var(--cui-duration-base) var(--cui-ease-out),
      transform var(--cui-duration-base) var(--cui-ease-spring);
  }

  .cui-pill.has-clear {
    border-right: 0;
    clip-path: polygon(6px 0%, 100% 0%, 100% 100%, 0% 100%, 0% 6px);
    background:
      linear-gradient(135deg, var(--pill-edge) 0 5.5px, transparent 5.8px),
      var(--cui-control-bg);
    background-origin: border-box;
  }

  .cui-pill.is-selected {
    --pill-edge: var(--cui-border-accent-hover);
    color: var(--cui-primary);
    background:
      linear-gradient(135deg, var(--pill-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--pill-edge) 0 5.5px, transparent 5.8px),
      var(--cui-control-selected-bg);
    background-origin: border-box;
    border-color: var(--pill-edge);
    box-shadow: var(--cui-control-glow);
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 24%, transparent));
  }

  .cui-pill.is-selected.has-clear {
    background:
      linear-gradient(135deg, var(--pill-edge) 0 5.5px, transparent 5.8px),
      var(--cui-control-selected-bg);
    background-origin: border-box;
  }

  .cui-pill:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  .cui-pill:focus-visible,
  .cui-pill-clear:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }
  .cui-pill:active:not(:disabled) {
    transform: scale(0.95);
  }

  @media (hover: hover) and (pointer: fine) {
    .cui-pill:hover:not(:disabled) {
      --pill-edge: var(--cui-border-accent-hover);
      color: var(--cui-text-primary);
      background-color: var(--cui-control-hover);
      border-color: var(--cui-border-accent-hover);
    }
    .cui-pill.is-selected:hover:not(:disabled) {
      --pill-edge: var(--cui-primary);
      color: var(--cui-primary);
      border-color: var(--cui-primary);
    }
  }

  .cui-pill-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    padding: 2px 5px;
    border-radius: var(--cui-radius-badge);
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    color: var(--cui-primary);
    font-size: 0.7rem;
  }

  .cui-pill-chevron {
    transition: transform var(--cui-duration-fast) var(--cui-ease-out);
  }
  .cui-pill-chevron.is-open {
    transform: rotate(180deg);
  }

  .cui-pill-clear {
    display: inline-grid;
    place-items: center;
    min-width: 30px;
    padding: 0 6px;
    border: 1px solid var(--cui-border-accent-hover);
    border-left: 1px solid color-mix(in srgb, var(--cui-primary) 24%, transparent);
    border-radius: 0;
    clip-path: polygon(0% 0%, 100% 0%, 100% calc(100% - 6px), calc(100% - 6px) 100%, 0% 100%);
    background:
      linear-gradient(315deg, var(--cui-border-accent-hover) 0 5.5px, transparent 5.8px),
      var(--cui-control-selected-bg);
    background-origin: border-box;
    color: var(--cui-primary);
    cursor: pointer;
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .cui-pill-clear:hover:not(:disabled) {
      background: var(--cui-tone-danger-bg);
      color: var(--cui-tone-danger-fg);
    }
  }

  @media (pointer: coarse) {
    .cui-pill,
    .cui-pill-clear {
      min-height: var(--cui-touch-min);
    }
    .cui-pill-clear {
      min-width: var(--cui-touch-min);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cui-pill:active:not(:disabled) {
      transform: none;
    }
    .cui-pill-chevron {
      transition: none;
    }
  }
</style>
