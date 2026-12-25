<!--
  TagPicker: chips for the chosen tags, a text field (Enter or comma adds),
  and one-click suggestions from the tags that already exist on the server.
-->
<script lang="ts">
  import { Plus } from 'lucide-svelte';
  import { Tag } from '@media-set/core-ui';
  import { normalizeTags, parseTagInput } from '$lib/services/libraryCrud';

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
      <Tag variant="user" size="sm" label={tag} removable {disabled} onRemove={() => remove(tag)} />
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
        <button
          type="button"
          class="cui-button tp-sg"
          data-variant="ghost"
          {disabled}
          onclick={() => add(s)}
        >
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
    gap: var(--cui-space-xs);
  }
  .tp-label {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  .tp-field {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-control-height);
    padding: var(--cui-space-xxs) var(--cui-space-xs);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-md);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .tp-field:focus-within {
    border-color: var(--cui-primary);
  }
  .tp-field:has(input:focus-visible) {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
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
    gap: var(--cui-space-xxs);
    padding: 0 0 0 var(--cui-space-xs);
    background: var(--cui-surface-selected);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }
  .tp-remove {
    display: inline-grid;
    place-items: center;
    width: 28px;
    height: 28px;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }
  .tp-input {
    flex: 1;
    min-width: 8ch;
    min-height: 30px;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    outline: none;
  }
  .tp-suggest {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .tp-sg {
    white-space: normal;
    min-height: 32px;
    padding: var(--cui-space-xxs) var(--cui-space-xs);
    font-size: var(--cui-text-xs);
  }
  .tp-hint {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }
  @media (hover: hover) {
    .tp-remove:hover {
      color: var(--cui-danger);
      background: var(--cui-surface-hover);
    }
  }
  @media (pointer: coarse) {
    .tp-remove,
    .tp-sg {
      min-height: var(--cui-touch-min);
      min-width: var(--cui-touch-min);
    }
    .tp-input {
      font-size: var(--cui-text-base);
    }
  }
</style>
