<!-- Lucian UX/UI Prompt #029 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#029 -->
<script lang="ts">
  import Tag from './Tag.svelte';

  interface Props {
    tags: string[];
    suggestions?: string[];
    label?: string;
    hint?: string;
    placeholder?: string;
    disabled?: boolean;
    onChange?: (next: string[]) => void;
  }

  let {
    tags = $bindable(),
    suggestions = [],
    label = 'Tags',
    hint = 'Press Enter or comma to add. Tags group titles for profiles and filters.',
    placeholder = 'e.g. 4k, kids',
    disabled = false,
    onChange,
  }: Props = $props();

  const uid = $props.id();
  let input = $state('');

  function normalize(list: string[]): string[] {
    const seen = new Set<string>();
    const out: string[] = [];
    for (const raw of list) {
      const cleaned = raw.trim();
      if (!cleaned) continue;
      const key = cleaned.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(cleaned);
    }
    return out;
  }

  function update(next: string[]) {
    tags = normalize(next);
    onChange?.(tags);
  }

  const chosen = $derived(new Set(tags.map((t) => t.toLowerCase())));
  const filtered = $derived(
    suggestions
      .filter((s) => !chosen.has(s.toLowerCase()))
      .filter((s) => !input.trim() || s.toLowerCase().includes(input.trim().toLowerCase()))
      .slice(0, 8),
  );

  function commit() {
    const parts = input
      .split(',')
      .map((p) => p.trim())
      .filter(Boolean);
    if (!parts.length) return;
    update([...tags, ...parts]);
    input = '';
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      commit();
    } else if (e.key === 'Backspace' && !input && tags.length > 0) {
      update(tags.slice(0, -1));
    }
  }
</script>

<div class="cui-tag-input">
  {#if label}
    <label class="cui-ti-label" for="{uid}-input">{label}</label>
  {/if}
  <div class="cui-ti-field" class:is-disabled={disabled}>
    {#each tags as tag (tag)}
      <Tag
        label={tag}
        variant="filter"
        size="sm"
        removable
        {disabled}
        onRemove={() => update(tags.filter((t) => t !== tag))}
      />
    {/each}
    <input
      id="{uid}-input"
      class="cui-ti-input"
      bind:value={input}
      onkeydown={handleKeydown}
      onblur={commit}
      placeholder={tags.length === 0 ? placeholder : ''}
      autocomplete="off"
      aria-describedby={hint ? `${uid}-hint` : undefined}
      {disabled}
    />
  </div>
  {#if filtered.length > 0}
    <div class="cui-ti-suggest" role="group" aria-label="Suggested tags">
      {#each filtered as suggestion (suggestion)}
        <Tag
          label="+ {suggestion}"
          variant="neutral"
          size="xs"
          {disabled}
          onClick={() => update([...tags, suggestion])}
        />
      {/each}
    </div>
  {/if}
  {#if hint}
    <p class="cui-ti-hint" id="{uid}-hint">{hint}</p>
  {/if}
</div>

<style>
  .cui-tag-input {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .cui-ti-label {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  .cui-ti-field {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-control-height);
    padding: var(--cui-space-xxs) var(--cui-space-xs);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-control-radius);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .cui-ti-field:focus-within {
    border-color: var(--cui-primary);
  }
  .cui-ti-field:has(input:focus-visible) {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }
  .cui-ti-field.is-disabled {
    opacity: 0.55;
  }
  .cui-ti-input {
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
  .cui-ti-suggest {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .cui-ti-hint {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }
  @media (max-width: 767px) {
    .cui-ti-input {
      font-size: var(--cui-text-base);
    }
  }
</style>
