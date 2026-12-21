<!--
  TagPicker: chips for the chosen tags, a text field (Enter or comma adds),
  and one-click suggestions from the tags that already exist on the server.
-->
<script lang="ts">
  import { Plus, X } from 'lucide-svelte';
  import { normalizeTags, parseTagInput } from './libraryCrud';

  interface Props {
    tags: string[];
    /** Existing tag labels to suggest. */
    suggestions?: string[];
    label?: string;
    hint?: string;
    disabled?: boolean;
  }

  let {
    tags = $bindable(),
    suggestions = [],
    label = 'Tags',
    hint = 'Press Enter or comma to add. Tags group titles for profiles and filters.',
    disabled = false,
  }: Props = $props();

  const uid = $props.id();
  let input = $state('');

  const chosen = $derived(new Set(tags.map((t) => t.toLowerCase())));
  const filtered = $derived(
    suggestions
      .filter((s) => !chosen.has(s.toLowerCase()))
      .filter((s) => !input.trim() || s.toLowerCase().includes(input.trim().toLowerCase()))
      .slice(0, 8),
  );

  function commit() {
    const next = parseTagInput(input);
    if (next.length === 0) return;
    tags = normalizeTags([...tags, ...next]);
    input = '';
  }

  function add(label: string) {
    tags = normalizeTags([...tags, label]);
  }

  function remove(label: string) {
    tags = tags.filter((t) => t !== label);
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      commit();
    } else if (e.key === 'Backspace' && !input && tags.length > 0) {
      tags = tags.slice(0, -1);
    }
  }
</script>

<div class="tag-picker">
  <label class="tp-label" for="{uid}-input">{label}</label>
  <div class="tp-field" class:is-disabled={disabled}>
    {#each tags as tag (tag)}
      <span class="tp-chip">
        <span>{tag}</span>
        <button
          type="button"
          class="tp-remove"
          aria-label="Remove tag {tag}"
          {disabled}
          onclick={() => remove(tag)}
        >
          <X size={14} aria-hidden="true" />
        </button>
      </span>
    {/each}
    <input
      id="{uid}-input"
      class="tp-input"
      bind:value={input}
      onkeydown={handleKeydown}
      onblur={commit}
      placeholder={tags.length === 0 ? 'e.g. 4k, kids' : ''}
      autocomplete="off"
      aria-describedby="{uid}-hint"
      {disabled}
    />
  </div>
  {#if filtered.length > 0}
    <div class="tp-suggest" role="group" aria-label="Existing tags">
      {#each filtered as s (s)}
        <button type="button" class="tp-sg" {disabled} onclick={() => add(s)}>
          <Plus size={14} aria-hidden="true" />{s}
        </button>
      {/each}
    </div>
  {/if}
  <p class="tp-hint" id="{uid}-hint">{hint}</p>
</div>

<style>
  .tag-picker {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tp-label {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
  }
  .tp-field {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-height: var(--cui-touch-min, 40px);
    padding: 4px 8px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .tp-field:focus-within {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }
  .tp-field.is-disabled {
    opacity: 0.6;
  }
  .tp-chip,
  .tp-sg {
    max-width: 100%;
    overflow-wrap: anywhere;
  }
  .tp-chip {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px 2px 2px 8px;
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    border-radius: var(--cui-radius-full);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }
  .tp-remove {
    display: inline-grid;
    place-items: center;
    width: 24px;
    height: 24px;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: var(--cui-radius-full);
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }
  .tp-remove:hover,
  .tp-remove:focus-visible {
    color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 14%, transparent);
  }
  .tp-input {
    flex: 1;
    min-width: 8ch;
    min-height: 30px;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-base);
    outline: none;
  }
  .tp-suggest {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tp-sg {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 28px;
    padding: 0 10px 0 6px;
    border: 1px dashed var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    cursor: pointer;
  }
  .tp-sg:hover,
  .tp-sg:focus-visible {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    color: var(--cui-text-primary);
  }
  .tp-hint {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }
  @media (pointer: coarse) {
    .tp-remove,
    .tp-sg {
      min-height: var(--cui-touch-min);
      min-width: var(--cui-touch-min);
    }
  }
</style>
