<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  interface Props {
    checked: boolean;
    label?: string;
    description?: string;
    disabled?: boolean;
    name?: string;
    onChange?: (checked: boolean) => void;
    onchange?: (checked: boolean) => void;
    'aria-label'?: string;
    class?: string;
  }

  let {
    checked = $bindable(),
    label,
    description,
    disabled = false,
    name,
    onChange,
    onchange,
    'aria-label': ariaLabel,
    class: cls = '',
  }: Props = $props();
</script>

<label class="cui-cb {cls}" class:is-disabled={disabled}>
  <input
    type="checkbox"
    class="cui-cb-input"
    {name}
    {disabled}
    aria-label={label ? undefined : ariaLabel}
    bind:checked
    onchange={() => {
      onChange?.(checked);
      onchange?.(checked);
    }}
  />
  <span class="cui-cb-box" aria-hidden="true">
    <svg viewBox="0 0 16 16" fill="none">
      <path d="M3.5 8.2 6.5 11.2 12.5 4.8" />
    </svg>
  </span>
  {#if label || description}
    <span class="cui-cb-text">
      {#if label}<span class="cui-cb-label">{label}</span>{/if}
      {#if description}<span class="cui-cb-desc">{description}</span>{/if}
    </span>
  {/if}
</label>

<style>
  .cui-cb {
    display: inline-flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    cursor: pointer;
    user-select: none;
  }
  .cui-cb.is-disabled {
    opacity: 0.48;
    cursor: not-allowed;
  }
  .cui-cb-input {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }
  .cui-cb-box {
    flex: none;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin-top: 1px;
    border: 1.5px solid var(--cui-input-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-input-bg);
    color: var(--cui-on-primary);
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      transform var(--cui-duration-base) var(--cui-ease-spring);
  }
  .cui-cb-box svg {
    width: 13px;
    height: 13px;
    stroke: currentColor;
    stroke-width: 2.3;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 16;
    stroke-dashoffset: 16;
    transition: stroke-dashoffset var(--cui-duration-base) var(--cui-ease-out);
  }
  .cui-cb-input:checked + .cui-cb-box {
    background: var(--cui-primary);
    border-color: var(--cui-primary);
    filter: drop-shadow(0 0 6px color-mix(in srgb, var(--cui-primary) 40%, transparent));
  }
  .cui-cb-input:checked + .cui-cb-box svg {
    stroke-dashoffset: 0;
  }
  .cui-cb-input:focus-visible + .cui-cb-box {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }
  .cui-cb-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cui-cb-label {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }
  .cui-cb-desc {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }
  @media (pointer: coarse) {
    .cui-cb {
      min-height: var(--cui-touch-min);
      align-items: center;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cui-cb-box,
    .cui-cb-box svg {
      transition: none;
    }
  }
</style>
