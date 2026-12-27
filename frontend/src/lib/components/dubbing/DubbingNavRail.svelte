<script lang="ts">
  import {
    Activity,
    AudioLines,
    BookOpen,
    ListOrdered,
    PanelLeftClose,
    PanelLeftOpen,
    Settings2,
    SlidersHorizontal,
  } from 'lucide-svelte';

  export type DubbingNavSection = 'queue' | 'cue-studio' | 'voices' | 'telemetry' | 'settings';

  interface Props {
    activeSection: DubbingNavSection;
    collapsed?: boolean;
    activeCount?: number;
    actionCount?: number;
    onSelect: (section: DubbingNavSection) => void;
    onToggleCollapse?: () => void;
  }

  let {
    activeSection,
    collapsed = false,
    activeCount = 0,
    actionCount = 0,
    onSelect,
    onToggleCollapse,
  }: Props = $props();

  const items: ReadonlyArray<{
    id: DubbingNavSection;
    label: string;
    shortLabel: string;
    description: string;
  }> = [
    {
      id: 'queue',
      label: 'Queue',
      shortLabel: 'Queue',
      description: 'Active batches, episodes & phase progress',
    },
    {
      id: 'cue-studio',
      label: 'Cue Studio',
      shortLabel: 'Studio',
      description: 'Waveform A/B review & 1-click resynth',
    },
    {
      id: 'voices',
      label: 'Voices & Series Bible',
      shortLabel: 'Voices',
      description: 'Speaker rosters, voiceprints & glossaries',
    },
    {
      id: 'telemetry',
      label: 'Telemetry',
      shortLabel: 'Metrics',
      description: '5-Pool slots, GPU VRAM & governor',
    },
    {
      id: 'settings',
      label: 'Settings',
      shortLabel: 'Config',
      description: 'Dubarr connection & runtime providers',
    },
  ];
</script>

<aside
  class="dnr"
  class:is-collapsed={collapsed}
  aria-label="Dubarr navigation rail"
  data-collapsed={collapsed ? 'true' : 'false'}
>
  <div class="dnr-brand">
    <span class="dnr-logo" aria-hidden="true">
      <AudioLines size={17} />
    </span>
    {#if !collapsed}
      <div class="dnr-brand-copy">
        <strong>Dubarr Studio</strong>
        <small>Lucian Obsidian</small>
      </div>
    {/if}
    {#if onToggleCollapse}
      <button
        type="button"
        class="dnr-collapse-btn"
        aria-label={collapsed ? 'Expand navigation rail' : 'Collapse navigation rail'}
        aria-expanded={!collapsed}
        title={collapsed ? 'Expand rail (240px)' : 'Collapse rail (64px)'}
        onclick={onToggleCollapse}
      >
        {#if collapsed}
          <PanelLeftOpen size={15} aria-hidden="true" />
        {:else}
          <PanelLeftClose size={15} aria-hidden="true" />
        {/if}
      </button>
    {/if}
  </div>

  <nav class="dnr-nav" aria-label="Dubarr sections">
    {#each items as item (item.id)}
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
        class="dnr-item"
        class:is-active={isActive}
        aria-current={isActive ? 'page' : undefined}
        title={collapsed ? item.label : item.description}
        onclick={() => onSelect(item.id)}
      >
        <span class="dnr-icon" aria-hidden="true">
          {#if item.id === 'queue'}
            <ListOrdered size={17} />
          {:else if item.id === 'cue-studio'}
            <SlidersHorizontal size={17} />
          {:else if item.id === 'voices'}
            <BookOpen size={17} />
          {:else if item.id === 'telemetry'}
            <Activity size={17} />
          {:else}
            <Settings2 size={17} />
          {/if}
        </span>
        {#if !collapsed}
          <span class="dnr-label">{item.label}</span>
          {#if badgeVal > 0}
            <span
              class="dnr-badge"
              class:is-warn={item.id === 'queue' && actionCount > 0}
            >
              {badgeVal}
            </span>
          {/if}
        {:else if badgeVal > 0}
          <span
            class="dnr-dot"
            class:is-warn={item.id === 'queue' && actionCount > 0}
            aria-label={`${badgeVal} items`}
          ></span>
        {/if}
      </button>
    {/each}
  </nav>
</aside>

<style>
  .dnr {
    flex: none;
    width: 240px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 10px;
    background: color-mix(in srgb, var(--cui-surface-1, #0b0d12) 94%, black);
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-md);
    align-self: stretch;
    transition: width 0.24s cubic-bezier(0.22, 1, 0.36, 1), padding 0.24s ease;
  }

  .dnr.is-collapsed {
    width: 64px;
    padding: 12px 8px;
  }

  .dnr-brand {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 36px;
    padding: 0 2px 10px;
    border-bottom: 1px solid var(--cui-line);
  }

  .dnr.is-collapsed .dnr-brand {
    flex-direction: column;
    gap: 8px;
  }

  .dnr-logo {
    flex: none;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    background: var(--cui-tone-primary-bg);
    border: 1px solid var(--cui-tone-primary-border);
    color: var(--cui-primary);
    clip-path: var(--cui-chamfer-xs);
  }

  .dnr-brand-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    line-height: 1.15;
  }

  .dnr-brand-copy strong {
    font-family: var(--cui-font-heading);
    font-size: 0.85rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dnr-brand-copy small {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .dnr-collapse-btn {
    flex: none;
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    cursor: pointer;
    clip-path: var(--cui-chamfer-xs);
    transition: color 0.15s ease, border-color 0.15s ease, background-color 0.15s ease;
  }

  .dnr-collapse-btn:hover {
    color: var(--cui-primary);
    border-color: var(--cui-tone-primary-border);
    background: var(--cui-surface-3);
  }

  .dnr-collapse-btn:focus-visible,
  .dnr-item:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
  }

  .dnr-nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .dnr-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 40px;
    padding: 0 10px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 0.8125rem / 1.2 var(--cui-font-body);
    text-align: left;
    cursor: pointer;
    clip-path: var(--cui-chamfer-sm);
    transition: background-color 0.18s ease, color 0.18s ease, border-color 0.18s ease;
  }

  .dnr.is-collapsed .dnr-item {
    justify-content: center;
    padding: 0;
  }

  .dnr-item:hover {
    color: var(--cui-text-primary);
    background: color-mix(in srgb, var(--cui-surface-3) 75%, transparent);
  }

  .dnr-item.is-active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    border-color: var(--cui-tone-primary-border);
    box-shadow: inset 3px 0 0 var(--cui-primary);
  }

  .dnr-icon {
    flex: none;
    display: grid;
    place-items: center;
  }

  .dnr-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dnr-badge {
    flex: none;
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

  .dnr-badge.is-warn {
    background: color-mix(in srgb, var(--cui-warning) 20%, transparent);
    color: var(--cui-warning);
  }

  .dnr-dot {
    position: absolute;
    top: 7px;
    right: 8px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--cui-primary);
  }

  .dnr-dot.is-warn {
    background: var(--cui-warning);
  }

  @media (max-width: 900px) {
    .dnr,
    .dnr.is-collapsed {
      width: 100%;
      padding: 8px;
    }

    .dnr-brand {
      display: none;
    }

    .dnr-nav {
      flex-direction: row;
      overflow-x: auto;
      gap: 6px;
    }

    .dnr-item {
      width: auto;
      flex: none;
      padding: 0 12px;
      min-height: 36px;
    }

    .dnr.is-collapsed .dnr-item {
      padding: 0 10px;
    }
  }
</style>
