<!-- Lucian UX/UI Prompt #092 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#092 -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    description?: string;
    icon?: Snippet;
    actions?: Snippet;
    class?: string;
  }

  let { title, description, icon, actions, class: cls = '' }: Props = $props();
</script>

<div class="cui-empty {cls}" role="status">
  {#if icon}
    <div class="cui-empty-icon" aria-hidden="true">{@render icon()}</div>
  {/if}
  <h3 class="cui-empty-title">{title}</h3>
  {#if description}
    <p class="cui-empty-desc">{description}</p>
  {/if}
  {#if actions}
    <div class="cui-empty-actions">{@render actions()}</div>
  {/if}
</div>

<style>
  .cui-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xl) var(--cui-space-lg);
    text-align: center;
    max-width: 480px;
    margin: var(--cui-space-lg) auto;
  }
  .cui-empty-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    margin-bottom: var(--cui-space-xxs);
    color: var(--cui-text-tertiary);
  }
  .cui-empty-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .cui-empty-desc {
    margin: 0;
    max-width: 42ch;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }
  .cui-empty-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-sm);
  }
</style>
