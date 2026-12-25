<script lang="ts" module>
  export type TagVariant = 'neutral' | 'format' | 'user' | 'filter' | 'media';
  export type TagSize = 'xs' | 'sm';
  export type TagAccent = 'none' | 'uhd' | 'hdr' | 'dv' | 'audio' | 'sub';
</script>

<script lang="ts">
  interface Props {
    label: string;
    variant?: TagVariant;
    size?: TagSize;
    accent?: TagAccent;
    mono?: boolean;
    selected?: boolean;
    removable?: boolean;
    disabled?: boolean;
    title?: string;
    onClick?: (e: MouseEvent) => void;
    onRemove?: () => void;
    class?: string;
  }

  let {
    label,
    variant = 'neutral',
    size = 'xs',
    accent = 'none',
    mono = false,
    selected = false,
    removable = false,
    disabled = false,
    title,
    onClick,
    onRemove,
    class: cls = '',
  }: Props = $props();

  const useMono = $derived(mono || variant === 'format');
  const displayLabel = $derived(variant === 'user' ? label.replace(/^#+/, '') : label);
</script>

{#if onClick && !removable}
  <button
    type="button"
    class="cui-tag cui-tag--{variant} cui-tag--{size} {cls}"
    class:cui-tag--mono={useMono}
    class:cui-tag--selected={selected}
    data-variant={variant}
    data-accent={accent !== 'none' ? accent : undefined}
    aria-pressed={selected}
    {disabled}
    {title}
    onclick={onClick}
  >
    {#if variant === 'user'}
      <span class="cui-tag-hash" aria-hidden="true">#</span>
    {/if}
    <span class="cui-tag-label">{displayLabel}</span>
  </button>
{:else}
  <span
    class="cui-tag cui-tag--{variant} cui-tag--{size} {cls}"
    class:cui-tag--mono={useMono}
    class:cui-tag--selected={selected}
    class:cui-tag--removable={removable}
    data-variant={variant}
    data-accent={accent !== 'none' ? accent : undefined}
    {title}
  >
    {#if variant === 'user'}
      <span class="cui-tag-hash" aria-hidden="true">#</span>
    {/if}
    <span class="cui-tag-label">{displayLabel}</span>
    {#if removable}
      <button
        type="button"
        class="cui-tag-remove"
        aria-label="Remove {displayLabel}"
        {disabled}
        onclick={() => onRemove?.()}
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
{/if}

<style>
  /*
   * Rounded obsidian metadata / user / filter pill.
   * Deliberately distinct from chamfered uppercase semantic <Badge>.
   */
  .cui-tag {
    --tag-edge: var(--cui-line-strong);
    --tag-bg: var(--cui-surface-2);
    display: inline-flex;
    align-items: center;
    gap: 3px;
    max-width: 100%;
    border: 1px solid var(--tag-edge);
    border-radius: var(--cui-radius-full);
    background: var(--tag-bg);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-body);
    font-weight: 500;
    letter-spacing: 0.01em;
    line-height: 1.1;
    text-transform: none;
    white-space: nowrap;
    vertical-align: middle;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .cui-tag--xs {
    padding: 2px 8px;
    font-size: var(--cui-text-xs);
  }
  .cui-tag--sm {
    padding: 4px 10px;
    font-size: var(--cui-text-xs);
  }

  .cui-tag--removable {
    padding-right: 2px;
  }

  .cui-tag--mono {
    font-family: var(--cui-font-mono);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .cui-tag--format {
    --tag-bg: var(--cui-surface-1);
    --tag-edge: var(--cui-line-strong);
    color: var(--cui-text-primary);
  }

  .cui-tag--format[data-accent='uhd'] {
    --tag-edge: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-line));
    color: var(--cui-primary);
  }

  .cui-tag--format[data-accent='hdr'] {
    --tag-edge: color-mix(in srgb, var(--cui-accent) 42%, var(--cui-line));
    color: var(--cui-accent);
  }

  .cui-tag--format[data-accent='dv'] {
    --tag-edge: color-mix(in srgb, var(--cui-gold) 42%, var(--cui-line));
    color: var(--cui-gold);
  }

  .cui-tag--format[data-accent='audio'] {
    --tag-edge: color-mix(in srgb, var(--cui-info) 40%, var(--cui-line));
    color: var(--cui-info);
  }

  .cui-tag--format[data-accent='sub'] {
    --tag-edge: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-line));
    color: var(--cui-secondary);
  }

  .cui-tag--user {
    --tag-bg: var(--cui-surface-2);
    --tag-edge: var(--cui-line-strong);
    color: var(--cui-text-primary);
  }

  .cui-tag-hash {
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-weight: 700;
    flex: none;
  }

  .cui-tag--media {
    --tag-bg: var(--cui-surface-2);
    --tag-edge: var(--cui-line);
    color: var(--cui-text-primary);
  }

  .cui-tag--selected,
  .cui-tag--filter {
    --tag-bg: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2));
    --tag-edge: var(--cui-control-selected-border);
    color: var(--cui-primary);
  }

  button.cui-tag {
    cursor: pointer;
  }
  button.cui-tag:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }
  @media (hover: hover) {
    button.cui-tag:hover:not(:disabled) {
      --tag-edge: var(--cui-border-accent-hover);
      color: var(--cui-text-primary);
    }
  }

  .cui-tag-label {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cui-tag-remove {
    position: relative;
    display: inline-grid;
    place-items: center;
    width: 20px;
    height: 20px;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: var(--cui-radius-full);
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .cui-tag-remove:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 1px;
  }
  @media (hover: hover) {
    .cui-tag-remove:hover:not(:disabled) {
      background: var(--cui-tone-danger-bg);
      color: var(--cui-tone-danger-fg);
    }
  }
  @media (pointer: coarse) {
    .cui-tag-remove::after {
      content: '';
      position: absolute;
      inset: -11px;
    }
  }
</style>