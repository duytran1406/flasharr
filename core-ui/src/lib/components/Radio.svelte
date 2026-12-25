<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  interface Props {
    group: string;
    value: string;
    label?: string;
    description?: string;
    name?: string;
    disabled?: boolean;
    onChange?: (value: string) => void;
    class?: string;
  }

  let {
    group = $bindable(),
    value,
    label,
    description,
    name,
    disabled = false,
    onChange,
    class: cls = '',
  }: Props = $props();
</script>

<label class="cui-radio {cls}" class:is-disabled={disabled}>
  <input
    type="radio"
    class="cui-radio-input"
    {name}
    {value}
    {disabled}
    bind:group
    onchange={() => onChange?.(value)}
  />
  <span class="cui-radio-ring" aria-hidden="true"><span class="cui-radio-dot"></span></span>
  {#if label || description}
    <span class="cui-radio-text">
      {#if label}<span class="cui-radio-label">{label}</span>{/if}
      {#if description}<span class="cui-radio-desc">{description}</span>{/if}
    </span>
  {/if}
</label>

<style>
  .cui-radio {
    display: inline-flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    cursor: pointer;
    user-select: none;
  }
  .cui-radio.is-disabled {
    opacity: 0.48;
    cursor: not-allowed;
  }
  .cui-radio-input {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }
  .cui-radio-ring {
    flex: none;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin-top: 1px;
    border: 1.5px solid var(--cui-input-border);
    border-radius: var(--cui-radius-full);
    background: var(--cui-input-bg);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .cui-radio-dot {
    width: 10px;
    height: 10px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-primary);
    transform: scale(0);
    transition: transform var(--cui-duration-base) var(--cui-ease-spring);
  }
  .cui-radio-input:checked + .cui-radio-ring {
    border-color: var(--cui-primary);
  }
  .cui-radio-input:checked + .cui-radio-ring .cui-radio-dot {
    transform: scale(1);
  }
  .cui-radio-input:focus-visible + .cui-radio-ring {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }
  .cui-radio-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cui-radio-label {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }
  .cui-radio-desc {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }
  @media (pointer: coarse) {
    .cui-radio {
      min-height: var(--cui-touch-min);
      align-items: center;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cui-radio-ring,
    .cui-radio-dot {
      transition: none;
    }
  }
</style>
