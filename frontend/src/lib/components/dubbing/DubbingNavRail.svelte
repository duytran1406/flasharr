<script lang="ts">
  import {
    Activity,
    BookOpen,
    ListOrdered,
    Settings2,
    SlidersHorizontal,
  } from 'lucide-svelte';

  export type DubbingNavSection = 'queue' | 'cue-studio' | 'voices' | 'telemetry' | 'settings';

  interface Props {
    activeSection: DubbingNavSection;
    activeCount?: number;
    actionCount?: number;
    onSelect: (section: DubbingNavSection) => void;
  }

  let {
    activeSection,
    activeCount = 0,
    actionCount = 0,
    onSelect,
  }: Props = $props();

  const items: ReadonlyArray<{
    id: DubbingNavSection;
    label: string;
    description: string;
  }> = [
    {
      id: 'queue',
      label: 'Queue',
      description: 'Active batches, episodes & phase progress',
    },
    {
      id: 'cue-studio',
      label: 'Cue Studio',
      description: 'Waveform A/B review & 1-click resynth',
    },
    {
      id: 'voices',
      label: 'Voices & Series Bible',
      description: 'Speaker rosters, voiceprints & glossaries',
    },
    {
      id: 'telemetry',
      label: 'Telemetry',
      description: 'GPU memory, worker pools & system pressure',
    },
    {
      id: 'settings',
      label: 'Settings',
      description: 'Dubarr connection & runtime providers',
    },
  ];

  function handleKeydown(event: KeyboardEvent, index: number) {
    let nextIndex: number | null = null;
    if (event.key === 'ArrowRight') nextIndex = (index + 1) % items.length;
    else if (event.key === 'ArrowLeft') nextIndex = (index - 1 + items.length) % items.length;
    else if (event.key === 'Home') nextIndex = 0;
    else if (event.key === 'End') nextIndex = items.length - 1;
    if (nextIndex === null) return;
    event.preventDefault();
    const target = items[nextIndex];
    if (!target) return;
    onSelect(target.id);
    const btn = document.getElementById(`dubbing-tab-${target.id}`);
    btn?.focus();
  }
</script>

<div class="dnt-shell cui-nav-shell">
  <div class="dnt-list cui-tabs" role="tablist" aria-label="Dubarr sections">
    {#each items as item, idx (item.id)}
      {@const isActive = activeSection === item.id}
      {@const badgeVal =
        item.id === 'queue'
          ? actionCount > 0
            ? actionCount
            : activeCount > 0
              ? activeCount
              : 0
          : 0}
      <button
        type="button"
        role="tab"
        id={`dubbing-tab-${item.id}`}
        class="dnt-tab cui-nav-tab"
        class:is-active={isActive}
        aria-selected={isActive}
        aria-controls="dubbing-tabpanel"
        tabindex={isActive ? 0 : -1}
        title={item.description}
        onclick={() => onSelect(item.id)}
        onkeydown={(e) => handleKeydown(e, idx)}
      >
        <span class="dnt-icon" aria-hidden="true">
          {#if item.id === 'queue'}
            <ListOrdered size={15} />
          {:else if item.id === 'cue-studio'}
            <SlidersHorizontal size={15} />
          {:else if item.id === 'voices'}
            <BookOpen size={15} />
          {:else if item.id === 'telemetry'}
            <Activity size={15} />
          {:else}
            <Settings2 size={15} />
          {/if}
        </span>
        <span class="dnt-label">{item.label}</span>
        {#if badgeVal > 0}
          <span class="dnt-badge" class:is-warn={item.id === 'queue' && actionCount > 0}>
            {badgeVal}
          </span>
        {/if}
      </button>
    {/each}
  </div>
</div>

<style>
  .dnt-shell {
    width: 100%;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
    border-bottom: 1px solid var(--cui-line);
  }

  .dnt-shell::-webkit-scrollbar {
    display: none;
  }

  .dnt-list {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: max-content;
  }

  .dnt-tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 42px;
    padding: 0 16px;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 0.8125rem / 1.2 var(--cui-font-body);
    white-space: nowrap;
    cursor: pointer;
    transition:
      color 0.18s var(--cui-ease-out, ease),
      background-color 0.18s var(--cui-ease-out, ease);
  }

  .dnt-tab::after {
    content: '';
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: 0;
    height: 2px;
    background: var(--cui-primary);
    transform: scaleX(0);
    transform-origin: center;
    transition: transform 0.22s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .dnt-tab:hover {
    color: var(--cui-text-primary);
    background: color-mix(in srgb, var(--cui-surface-2) 65%, transparent);
  }

  .dnt-tab.is-active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 8%, transparent);
  }

  .dnt-tab.is-active::after {
    transform: scaleX(1);
  }

  .dnt-tab:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .dnt-icon {
    display: inline-grid;
    place-items: center;
    flex: none;
  }

  .dnt-label {
    white-space: nowrap;
  }

  .dnt-badge {
    min-width: 20px;
    height: 18px;
    padding: 0 6px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    background: color-mix(in srgb, var(--cui-primary) 18%, transparent);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .dnt-badge.is-warn {
    background: color-mix(in srgb, var(--cui-warning) 20%, transparent);
    color: var(--cui-warning);
  }

  @media (max-width: 640px) {
    .dnt-tab {
      min-height: 36px;
      padding: 0 11px;
      gap: 6px;
      font-size: 0.78rem;
    }
  }
</style>
