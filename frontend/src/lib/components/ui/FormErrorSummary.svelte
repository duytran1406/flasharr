<!-- Lucian UX/UI Prompt #244 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#244 -->
<script lang="ts">
  import { scrollAndFocusField, type ValidationSummaryItem } from './formValidation';

  interface Props {
    items: ValidationSummaryItem[];
    onJump?: (fieldId: string) => void;
  }

  let { items, onJump }: Props = $props();

  const activeCount = $derived(items.filter((item) => !item.fixed).length);
  const open = $derived(activeCount > 0);

  function jumpTo(e: MouseEvent, fieldId: string) {
    e.preventDefault();
    if (onJump) onJump(fieldId);
    else scrollAndFocusField(fieldId);
  }
</script>

<div class="ux u244-sm" class:is-err={open} role="alert" aria-live="polite">
  <div>
    <div class="u244-sb">
      <b>
        <i aria-hidden="true">!</i>
        <span>
          {activeCount}
          {activeCount === 1 ? 'field needs' : 'fields need'} attention
        </span>
      </b>
      {#if items.length > 0}
        <ul>
          {#each items as item (item.key)}
            <li class:is-fixed={item.fixed}>
              <a href={`#${item.fieldId}`} onclick={(e) => jumpTo(e, item.fieldId)}>
                {item.label}
              </a>
              {#if !item.fixed && item.message}
                <span class="u244-reason"> — {item.message}</span>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
</div>

<style>
  .u244-sm {
    display: grid;
    grid-template-rows: 0fr;
    margin-bottom: 0;
    transition:
      grid-template-rows 0.4s cubic-bezier(0.3, 1, 0.4, 1),
      margin-bottom 0.4s;
  }

  .u244-sm > div {
    min-height: 0;
    overflow: hidden;
  }

  .u244-sm.is-err {
    grid-template-rows: 1fr;
    margin-bottom: var(--cui-space-xs);
  }

  .u244-sb {
    padding: 11px 13px;
    border-radius: 13px;
    background: color-mix(in srgb, var(--ux-danger) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ux-danger) 36%, transparent);
  }

  .u244-sb b {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    font-weight: 800;
    color: var(--ux-danger);
  }

  .u244-sb b i {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--ux-danger);
    color: var(--ux-accent-ink);
    font-style: normal;
    font-size: 10px;
    font-weight: 900;
    display: grid;
    place-items: center;
    flex: none;
  }

  .u244-sb ul {
    margin: 6px 0 0;
    padding: 0 0 0 23px;
    font-size: 11.5px;
    font-weight: 650;
  }

  .u244-sb li {
    margin-top: 3px;
    transition: opacity 0.25s;
    color: var(--ux-ink-2);
  }

  .u244-sb li.is-fixed {
    opacity: 0.45;
    text-decoration: line-through;
  }

  .u244-sb a {
    color: var(--ux-danger);
    text-underline-offset: 2px;
    cursor: pointer;
    font-weight: 700;
  }

  .u244-sb a:focus-visible {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
    border-radius: 4px;
  }

  .u244-reason {
    color: var(--ux-ink-2);
    font-weight: 500;
  }

  @media (prefers-reduced-motion: reduce) {
    .u244-sm,
    .u244-sb li {
      transition: none;
    }
  }
</style>
