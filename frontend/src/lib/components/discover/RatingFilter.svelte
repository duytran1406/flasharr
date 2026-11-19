<script lang="ts">
  interface Props {
    min: number;
    max: number;
    onchangemin: (n: number) => void;
    onchangemax: (n: number) => void;
  }

  let { min, max, onchangemin, onchangemax }: Props = $props();

  let active = $derived(min > 0 || max < 10);
  let label = $derived(active ? `${min.toFixed(1)} – ${max.toFixed(1)}` : 'Rating');

  let open = $state(false);

  function toggle() {
    open = !open;
  }

  function close() {
    open = false;
  }
</script>

<svelte:window onclick={close} />

<div class="rating-filter">
  <button
    type="button"
    class="rating-btn"
    class:active
    onclick={(e) => {
      e.stopPropagation();
      toggle();
    }}
  >
    <span class="material-icons" aria-hidden="true" class:lit={active}>star</span>
    <span>{label}</span>
  </button>

  {#if open}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="panel" onclick={(e) => e.stopPropagation()}>
      <label class="row">
        <span>Min: <strong>{min.toFixed(1)}</strong></span>
        <input
          type="range"
          min="0"
          max="10"
          step="0.5"
          value={min}
          onchange={(e) => onchangemin(Number((e.currentTarget as HTMLInputElement).value))}
        />
      </label>
      <label class="row">
        <span>Max: <strong>{max.toFixed(1)}</strong></span>
        <input
          type="range"
          min="0"
          max="10"
          step="0.5"
          value={max}
          onchange={(e) => onchangemax(Number((e.currentTarget as HTMLInputElement).value))}
        />
      </label>
    </div>
  {/if}
</div>

<style>
  .rating-filter {
    position: relative;
  }
  .rating-btn {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs, 6px);
    padding: 0 var(--cui-space-sm, 10px);
    min-height: var(--cui-touch-min, 36px);
    background: var(--cui-surface-elevated, #111827);
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
    border-radius: var(--cui-radius-md, 8px);
    color: var(--cui-text-secondary, #9ca3af);
    font-size: var(--cui-text-sm, 0.875rem);
    font-weight: 600;
    cursor: pointer;
  }
  .rating-btn.active {
    color: var(--cui-text-primary, #fff);
    border-color: var(--cui-primary, #a78bfa);
  }
  .material-icons {
    font-size: 1rem;
    color: var(--cui-text-tertiary, #6b7280);
  }
  .material-icons.lit {
    color: var(--cui-warning, #f59e0b);
  }
  .panel {
    position: absolute;
    top: calc(100% + var(--cui-space-xs, 6px));
    left: 0;
    z-index: 20;
    min-width: 16rem;
    padding: var(--cui-space-md, 12px);
    background: var(--cui-surface-elevated, #111827);
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.08));
    border-radius: var(--cui-radius-md, 8px);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.4);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm, 10px);
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-2xs, 2px);
    color: var(--cui-text-secondary, #9ca3af);
    font-size: var(--cui-text-xs, 0.75rem);
  }
  .row strong {
    color: var(--cui-text-primary, #fff);
    font-variant-numeric: tabular-nums;
  }
  input[type='range'] {
    accent-color: var(--cui-primary, #a78bfa);
    width: 100%;
  }
</style>
