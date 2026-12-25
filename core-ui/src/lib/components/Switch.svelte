<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  interface Props {
    checked: boolean;
    label?: string;
    description?: string;
    tone?: 'primary' | 'secondary' | 'danger';
    size?: 'sm' | 'md';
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
    tone = 'primary',
    size = 'md',
    disabled = false,
    name,
    onChange,
    onchange,
    'aria-label': ariaLabel,
    class: cls = '',
  }: Props = $props();

  const uid = $props.id();
</script>

<label
  class="cui-switch-row cui-switch-row--{size} cui-switch-row--{tone} {cls}"
  class:has-text={Boolean(label || description)}
  class:is-disabled={disabled}
>
  {#if label || description}
    <span class="cui-sw-text">
      {#if label}<span class="cui-sw-label">{label}</span>{/if}
      {#if description}<span class="cui-sw-desc" id="{uid}-desc">{description}</span>{/if}
    </span>
  {/if}
  <input
    type="checkbox"
    role="switch"
    class="cui-sw-input"
    {name}
    {disabled}
    aria-label={label ? undefined : ariaLabel}
    aria-checked={checked}
    aria-describedby={description ? `${uid}-desc` : undefined}
    bind:checked
    onchange={() => {
      onChange?.(checked);
      onchange?.(checked);
    }}
  />
  <span class="cui-sw-track" aria-hidden="true"><span class="cui-sw-thumb"></span></span>
</label>

<style>
  .cui-switch-row {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
    cursor: pointer;
    user-select: none;
    --sw-color: var(--cui-primary);
  }
  .cui-switch-row.has-text {
    display: flex;
    width: 100%;
    min-height: var(--cui-row-height);
    padding-block: var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-line);
  }
  .cui-switch-row--secondary {
    --sw-color: var(--cui-secondary);
  }
  .cui-switch-row--danger {
    --sw-color: var(--cui-danger);
  }
  .cui-switch-row.is-disabled {
    opacity: 0.48;
    cursor: not-allowed;
  }

  .cui-sw-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .cui-sw-label {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
    line-height: 1.35;
  }
  .cui-sw-desc {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }

  .cui-sw-input {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }

  .cui-sw-track {
    position: relative;
    flex: none;
    width: 50px;
    height: 28px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--cui-input-border) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--cui-input-border) 0 5.5px, transparent 5.8px),
      var(--cui-surface-3);
    background-origin: border-box;
    box-shadow: inset 0 0 0 1px var(--cui-input-border);
    transition: background-color 0.28s var(--cui-ease-out);
  }
  .cui-switch-row--sm .cui-sw-track {
    width: 44px;
    height: 24px;
  }

  .cui-sw-thumb {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 22px;
    height: 22px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-text-primary);
    box-shadow: 0 1px 3px var(--cui-shadow-color);
    transition:
      transform 0.48s cubic-bezier(0.3, 1.5, 0.5, 1),
      width 0.26s cubic-bezier(0.3, 1.5, 0.5, 1),
      background-color 0.2s var(--cui-ease-out);
  }
  .cui-switch-row--sm .cui-sw-thumb {
    width: 18px;
    height: 18px;
  }

  .cui-sw-input:checked + .cui-sw-track {
    background: var(--sw-color);
    box-shadow: inset 0 0 0 1px var(--sw-color);
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--sw-color) 42%, transparent));
  }
  .cui-sw-input:checked + .cui-sw-track .cui-sw-thumb {
    transform: translateX(22px);
    background: var(--cui-on-primary);
  }
  .cui-switch-row--sm .cui-sw-input:checked + .cui-sw-track .cui-sw-thumb {
    transform: translateX(20px);
  }

  .cui-switch-row:not(.is-disabled):active .cui-sw-thumb {
    width: 28px;
  }
  .cui-switch-row--sm:not(.is-disabled):active .cui-sw-thumb {
    width: 23px;
  }
  .cui-switch-row:not(.is-disabled):active .cui-sw-input:checked + .cui-sw-track .cui-sw-thumb {
    transform: translateX(16px);
  }
  .cui-switch-row--sm:not(.is-disabled):active
    .cui-sw-input:checked
    + .cui-sw-track
    .cui-sw-thumb {
    transform: translateX(15px);
  }

  .cui-sw-input:focus-visible + .cui-sw-track {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  @media (pointer: coarse) {
    .cui-switch-row:not(.has-text) {
      min-height: var(--cui-touch-min);
      min-width: var(--cui-touch-min);
      justify-content: center;
    }
  }
  @media (forced-colors: active) {
    .cui-sw-input {
      position: static;
      width: auto;
      height: auto;
      opacity: 1;
      pointer-events: auto;
    }
    .cui-sw-track {
      display: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cui-sw-track,
    .cui-sw-thumb {
      transition: none;
    }
  }
</style>
