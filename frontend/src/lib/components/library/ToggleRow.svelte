<!--
  ToggleRow: a labelled on/off switch with one line of plain-English help.
  The native checkbox carries state and focus; the track is decoration.
-->
<script lang="ts">
  interface Props {
    checked: boolean;
    label: string;
    description?: string;
    disabled?: boolean;
    tone?: 'primary' | 'danger';
    onchange?: (checked: boolean) => void;
  }

  let {
    checked = $bindable(),
    label,
    description = '',
    disabled = false,
    tone = 'primary',
    onchange,
  }: Props = $props();

  const uid = $props.id();
</script>

<label class="toggle-row" class:danger={tone === 'danger'} class:is-disabled={disabled}>
  <span class="tr-text">
    <span class="tr-label">{label}</span>
    {#if description}
      <span class="tr-desc" id="{uid}-desc">{description}</span>
    {/if}
  </span>
  <input
    class="tr-input"
    type="checkbox"
    role="switch"
    bind:checked
    {disabled}
    aria-describedby={description ? `${uid}-desc` : undefined}
    onchange={() => onchange?.(checked)}
  />
  <span class="tr-track" aria-hidden="true"><span class="tr-thumb"></span></span>
</label>

<style>
  .toggle-row {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    min-height: 48px;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    cursor: pointer;
    -webkit-user-select: none;
    user-select: none;
  }
  .toggle-row.is-disabled {
    cursor: not-allowed;
    opacity: 0.6;
  }
  .tr-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .tr-label {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .tr-desc {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    line-height: 1.4;
  }
  .tr-input {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }
  .tr-track {
    position: relative;
    flex: none;
    width: 38px;
    height: 22px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-3);
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--cui-text-primary) 22%, transparent);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .tr-thumb {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-text-secondary);
    transition:
      transform var(--cui-duration-fast) var(--cui-ease-emphasized),
      background-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .tr-input:checked + .tr-track {
    background: color-mix(in srgb, var(--cui-primary) 70%, var(--cui-surface-2));
  }
  .danger .tr-input:checked + .tr-track {
    background: color-mix(in srgb, var(--cui-danger) 70%, var(--cui-surface-2));
  }
  .tr-input:checked + .tr-track .tr-thumb {
    transform: translateX(16px);
    background: var(--cui-surface-0);
  }
  .tr-input:focus-visible + .tr-track {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .tr-thumb,
    .tr-track {
      transition: none;
    }
  }
</style>
