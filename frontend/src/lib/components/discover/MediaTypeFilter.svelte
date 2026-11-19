<script lang="ts">
  import type { DiscoverKind } from '$lib/stores/discover.svelte';

  interface Props {
    kind: DiscoverKind;
    onchange: (kind: DiscoverKind) => void;
  }

  let { kind, onchange }: Props = $props();

  const options: Array<{ value: DiscoverKind; label: string; icon: string }> = [
    { value: 'movie', label: 'Movies', icon: 'movie' },
    { value: 'series', label: 'TV', icon: 'live_tv' },
  ];
</script>

<div class="media-toggle" role="tablist" aria-label="Media type">
  {#each options as opt (opt.value)}
    <button
      type="button"
      role="tab"
      aria-selected={kind === opt.value}
      class:active={kind === opt.value}
      onclick={() => onchange(opt.value)}
    >
      <span class="material-icons" aria-hidden="true">{opt.icon}</span>
      <span>{opt.label}</span>
    </button>
  {/each}
</div>

<style>
  .media-toggle {
    display: inline-flex;
    padding: var(--cui-space-2xs, 2px);
    background: var(--cui-surface-elevated, #111827);
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
    border-radius: var(--cui-radius-md, 8px);
    gap: var(--cui-space-2xs, 2px);
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs, 6px);
    padding: 0.5rem 0.9rem;
    min-height: var(--cui-touch-min, 36px);
    background: transparent;
    color: var(--cui-text-secondary, #9ca3af);
    border: none;
    border-radius: calc(var(--cui-radius-md, 8px) - 2px);
    font-size: var(--cui-text-sm, 0.875rem);
    font-weight: 600;
    letter-spacing: 0.02em;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast, 120ms) ease,
      color var(--cui-duration-fast, 120ms) ease;
  }
  button:hover {
    color: var(--cui-text-primary, #fff);
  }
  button.active {
    background: var(--cui-surface-focus, rgba(139, 92, 246, 0.18));
    color: var(--cui-primary, #a78bfa);
  }
  .material-icons {
    font-size: 1rem;
  }
</style>
