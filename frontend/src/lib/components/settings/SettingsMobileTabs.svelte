<script lang="ts">
  import { tick } from 'svelte';
  import { SETTINGS_TABS, nextSettingsTab, type SettingsTabId } from './settingsTabs';

  interface Props {
    active: SettingsTabId | null;
    onSelect?: (tab: SettingsTabId) => void;
  }

  let { active, onSelect }: Props = $props();

  let barEl = $state<HTMLDivElement | undefined>();
  let fadeStart = $state(false);
  let fadeEnd = $state(false);

  const focusableTabId = $derived(active ?? SETTINGS_TABS[0].id);

  function updateFade() {
    if (!barEl) {
      fadeStart = false;
      fadeEnd = false;
      return;
    }
    const maxScroll = barEl.scrollWidth - barEl.clientWidth;
    fadeStart = barEl.scrollLeft > 4;
    fadeEnd = maxScroll - barEl.scrollLeft > 4;
  }

  $effect(() => {
    const currentActive = active;
    if (!barEl) return;
    tick().then(() => {
      if (currentActive) {
        const activeBtn = document.getElementById(`settings-mobile-tab-${currentActive}`);
        activeBtn?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      }
      updateFade();
    });
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(updateFade);
    ro.observe(barEl);
    return () => ro.disconnect();
  });

  function handleKeydown(event: KeyboardEvent, current: SettingsTabId) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const next = nextSettingsTab(current, event.key);
    onSelect?.(next);
    tick().then(() => {
      const nextBtn = document.getElementById(`settings-mobile-tab-${next}`);
      nextBtn?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      nextBtn?.focus();
    });
  }
</script>

<div
  class="mobile-tab-bar"
  class:fade-start={fadeStart}
  class:fade-end={fadeEnd}
  role="tablist"
  aria-label="Settings sections"
  bind:this={barEl}
  onscroll={updateFade}
>
  {#each SETTINGS_TABS as tab (tab.id)}
    <button
      id={`settings-mobile-tab-${tab.id}`}
      type="button"
      class="mobile-tab"
      class:active={active === tab.id}
      role="tab"
      aria-selected={active === tab.id}
      aria-controls={`settings-tabpanel-${tab.id}`}
      tabindex={focusableTabId === tab.id ? 0 : -1}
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

  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .mobile-tab-bar {
      position: sticky;
      top: 0;
      z-index: var(--cui-z-raised);
      display: flex;
      gap: 2px;
      overflow-x: auto;
      scrollbar-width: none;
      scroll-padding-inline: 24px;
      background: var(--cui-input-bg);
      border: 1px solid var(--cui-glass-border);
      border-radius: var(--cui-radius-control, 8px);
      padding: 4px;
      flex-shrink: 0;
    }
    .mobile-tab-bar.fade-end:not(.fade-start) {
      mask-image: linear-gradient(to right, black 0%, black calc(100% - 24px), transparent 100%);
      -webkit-mask-image: linear-gradient(
        to right,
        black 0%,
        black calc(100% - 24px),
        transparent 100%
      );
    }
    .mobile-tab-bar.fade-start:not(.fade-end) {
      mask-image: linear-gradient(to right, transparent 0%, black 24px, black 100%);
      -webkit-mask-image: linear-gradient(to right, transparent 0%, black 24px, black 100%);
    }
    .mobile-tab-bar.fade-start.fade-end {
      mask-image: linear-gradient(
        to right,
        transparent 0%,
        black 24px,
        black calc(100% - 24px),
        transparent 100%
      );
      -webkit-mask-image: linear-gradient(
        to right,
        transparent 0%,
        black 24px,
        black calc(100% - 24px),
        transparent 100%
      );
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
