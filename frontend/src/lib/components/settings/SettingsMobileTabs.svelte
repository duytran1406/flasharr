<script lang="ts">
  import { SETTINGS_TABS, nextSettingsTab, type SettingsTabId } from './settingsTabs';

  interface Props {
    active: SettingsTabId;
    onSelect?: (tab: SettingsTabId) => void;
  }

  let { active, onSelect }: Props = $props();

  function handleKeydown(event: KeyboardEvent, current: SettingsTabId) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const next = nextSettingsTab(current, event.key);
    onSelect?.(next);
    queueMicrotask(() => document.getElementById(`settings-mobile-tab-${next}`)?.focus());
  }
</script>

<div class="mobile-tab-bar" role="tablist" aria-label="Settings sections">
  {#each SETTINGS_TABS as tab (tab.id)}
    <button
      id={`settings-mobile-tab-${tab.id}`}
      type="button"
      class="mobile-tab"
      class:active={active === tab.id}
      role="tab"
      aria-selected={active === tab.id}
      aria-controls={`settings-tabpanel-${tab.id}`}
      tabindex={active === tab.id ? 0 : -1}
      onclick={() => onSelect?.(tab.id)}
      onkeydown={(event) => handleKeydown(event, tab.id)}
    >
      <span class="material-icons" aria-hidden="true">{tab.icon}</span>
      <span>{tab.label}</span>
    </button>
  {/each}
</div>

<style>
  .mobile-tab-bar {
    display: none;
  }

  @media (max-width: 767px) {
    .mobile-tab-bar {
      position: sticky;
      top: 0;
      z-index: var(--cui-z-raised);
      display: flex;
      gap: 2px;
      overflow-x: auto;
      scrollbar-width: none;
      background: var(--cui-input-bg);
      border: 1px solid var(--cui-glass-border);
      border-radius: var(--cui-radius-control, 8px);
      padding: 4px;
      flex-shrink: 0;
    }
    .mobile-tab-bar::-webkit-scrollbar {
      display: none;
    }
    .mobile-tab {
      display: flex;
      min-width: max-content;
      min-height: 36px;
      align-items: center;
      justify-content: center;
      gap: 0.35rem;
      padding: 0 0.72rem;
      background: transparent;
      border: 1px solid transparent;
      border-radius: var(--cui-radius-sm, 6px);
      color: var(--cui-text-tertiary);
      font-size: 0.7rem;
      font-weight: 800;
      font-family: var(--cui-font-mono);
      letter-spacing: 0.07em;
      text-transform: uppercase;
      cursor: pointer;
      transition:
        color var(--cui-duration-fast) var(--cui-ease-standard),
        background var(--cui-duration-fast) var(--cui-ease-standard),
        border-color var(--cui-duration-fast) var(--cui-ease-standard);
    }
    .mobile-tab .material-icons {
      font-size: 0.96rem;
    }
    .mobile-tab:hover:not(.active) {
      color: var(--cui-text-secondary);
    }
    .mobile-tab.active {
      background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
      border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
      box-shadow: 0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent);
      color: var(--cui-primary);
      text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
    }
    .mobile-tab:focus-visible {
      outline: 2px solid var(--cui-primary);
      outline-offset: 2px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .mobile-tab {
      transition: none;
    }
  }
</style>
