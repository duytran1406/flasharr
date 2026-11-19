<script lang="ts">
  interface Props {
    year: number | null;
    onchange: (year: number | null) => void;
  }

  let { year, onchange }: Props = $props();

  const CURRENT_YEAR = new Date().getFullYear();
  const MIN_YEAR = 1900;
  const MAX_YEAR = CURRENT_YEAR + 2;

  let text = $derived(year != null ? String(year) : '');

  function handleInput(e: Event) {
    const v = (e.currentTarget as HTMLInputElement).value.trim();
    if (!v) {
      onchange(null);
      return;
    }
    const n = Number(v);
    if (Number.isFinite(n) && n >= MIN_YEAR && n <= MAX_YEAR) onchange(n);
  }

  function clear() {
    onchange(null);
  }
</script>

<label class="year-filter">
  <span class="material-icons" aria-hidden="true">calendar_today</span>
  <span class="year-label">Year</span>
  <input
    type="number"
    class="year-input"
    inputmode="numeric"
    min={MIN_YEAR}
    max={MAX_YEAR}
    placeholder="Any"
    value={text}
    oninput={handleInput}
  />
  {#if year != null}
    <button type="button" class="clear-x" aria-label="Clear year" onclick={clear}>×</button>
  {/if}
</label>

<style>
  .year-filter {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs, 6px);
    padding: 0 var(--cui-space-sm, 10px);
    min-height: var(--cui-touch-min, 36px);
    background: var(--cui-surface-elevated, #111827);
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
    border-radius: var(--cui-radius-md, 8px);
    color: var(--cui-text-secondary, #9ca3af);
  }
  .year-filter:focus-within {
    border-color: var(--cui-primary, #a78bfa);
  }
  .material-icons {
    font-size: 1rem;
  }
  .year-label {
    font-size: var(--cui-text-sm, 0.875rem);
    font-weight: 600;
    color: var(--cui-text-secondary, #9ca3af);
  }
  .year-input {
    width: 4.5rem;
    background: transparent;
    border: none;
    color: var(--cui-text-primary, #fff);
    font-size: var(--cui-text-sm, 0.875rem);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    padding: 0.2rem 0;
  }
  .year-input::placeholder {
    color: var(--cui-text-disabled, #4b5563);
  }
  .year-input::-webkit-outer-spin-button,
  .year-input::-webkit-inner-spin-button {
    -webkit-appearance: none;
    appearance: none;
    margin: 0;
  }
  .year-input[type='number'] {
    -moz-appearance: textfield;
    appearance: textfield;
  }
  .clear-x {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.25rem;
    height: 1.25rem;
    padding: 0;
    background: var(--cui-surface-focus, rgba(139, 92, 246, 0.18));
    border: none;
    border-radius: var(--cui-radius-full, 999px);
    color: var(--cui-primary, #a78bfa);
    font-size: 0.9rem;
    line-height: 1;
    cursor: pointer;
  }
</style>
