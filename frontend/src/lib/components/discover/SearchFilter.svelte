<script lang="ts">
  interface Props {
    q: string;
    oninput: (q: string) => void;
  }

  let { q, oninput }: Props = $props();
</script>

<label class="search-filter">
  <span class="material-icons" aria-hidden="true">search</span>
  <input
    id="filter-search"
    type="search"
    placeholder="Search titles…"
    autocomplete="off"
    spellcheck="false"
    value={q}
    oninput={(e) => oninput((e.currentTarget as HTMLInputElement).value)}
  />
</label>

<style>
  .search-filter {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs, 6px);
    padding: 0 var(--cui-space-sm, 10px);
    min-height: var(--cui-touch-min, 36px);
    flex: 1 1 16rem;
    min-width: 12rem;
    background: var(--cui-surface-elevated, #111827);
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
    border-radius: var(--cui-radius-md, 8px);
    color: var(--cui-text-secondary, #9ca3af);
  }
  .search-filter:focus-within {
    border-color: var(--cui-primary, #a78bfa);
  }
  .material-icons {
    font-size: 1rem;
  }
  input {
    flex: 1;
    background: transparent;
    border: none;
    color: var(--cui-text-primary, #fff);
    font-size: var(--cui-text-sm, 0.875rem);
    padding: 0.2rem 0;
  }
  input::placeholder {
    color: var(--cui-text-disabled, #4b5563);
  }
  input::-webkit-search-cancel-button {
    -webkit-appearance: none;
  }
</style>
