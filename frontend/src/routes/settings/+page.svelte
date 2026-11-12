<script lang="ts">
  /**
   * Settings: a tab switcher. General, Accounts and Integrations work on the new
   * API (task M1-10); the other tabs arrive with their slices.
   */
  import { page } from '$app/state';
  import SettingsMobileTabs from '$lib/components/settings/SettingsMobileTabs.svelte';
  import {
    SETTINGS_TABS,
    nextSettingsTab,
    type SettingsTabId,
  } from '$lib/components/settings/settingsTabs';
  import AccountsTab from '$lib/components/settings/tabs/AccountsTab.svelte';
  import GeneralTab from '$lib/components/settings/tabs/GeneralTab.svelte';
  import IntegrationsTab from '$lib/components/settings/tabs/IntegrationsTab.svelte';
  import NotInThisBuild from '$lib/components/ui/NotInThisBuild.svelte';

  const BUILT: ReadonlySet<SettingsTabId> = new Set(['general', 'accounts', 'integrations']);

  function isTab(value: string | null): value is SettingsTabId {
    return SETTINGS_TABS.some((tab) => tab.id === value);
  }

  const requested = page.url.searchParams.get('tab');
  let active = $state<SettingsTabId>(isTab(requested) ? requested : 'general');
  const activeTab = $derived(SETTINGS_TABS.find((tab) => tab.id === active) ?? SETTINGS_TABS[0]);

  /** `?tab=` opens a tab directly (for example from "Settings → Accounts"). */
  function select(tab: SettingsTabId) {
    active = tab;
  }

  function onKeydown(event: KeyboardEvent) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const next = nextSettingsTab(active, event.key);
    select(next);
    queueMicrotask(() => document.getElementById(`settings-tab-${next}`)?.focus());
  }
</script>

<svelte:head>
  <title>Settings - Flasharr</title>
</svelte:head>

<div class="settings">
  <SettingsMobileTabs {active} onSelect={select} />
  <div class="tabs" role="tablist" aria-label="Settings sections">
    {#each SETTINGS_TABS as tab (tab.id)}
      <button
        id={`settings-tab-${tab.id}`}
        type="button"
        role="tab"
        class:active={active === tab.id}
        aria-selected={active === tab.id}
        aria-controls={`settings-tabpanel-${tab.id}`}
        tabindex={active === tab.id ? 0 : -1}
        onclick={() => select(tab.id)}
        onkeydown={onKeydown}
      >
        <span class="material-icons" aria-hidden="true">{tab.icon}</span>{tab.label}
      </button>
    {/each}
  </div>

  <div
    id={`settings-tabpanel-${active}`}
    class="panel"
    role="tabpanel"
    aria-labelledby={`settings-tab-${active}`}
  >
    {#if active === 'general'}
      <GeneralTab />
    {:else if active === 'accounts'}
      <AccountsTab />
    {:else if active === 'integrations'}
      <IntegrationsTab />
    {:else if !BUILT.has(active)}
      <NotInThisBuild label={activeTab.label} showSettingsLink={false} />
    {/if}
  </div>
</div>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    max-width: 960px;
    margin: 0 auto;
    padding: 1.5rem;
  }

  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    padding: 0.35rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    background: var(--cui-glass-heavy);
  }

  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-height: var(--cui-touch-min);
    padding: 0.4rem 0.85rem;
    border: 0;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    font: inherit;
    font-size: 0.85rem;
    cursor: pointer;
  }

  .tabs button .material-icons {
    font-size: 1.1rem;
  }

  .tabs button.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    color: var(--cui-primary);
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  @media (max-width: 767px) {
    .settings {
      padding: 1rem;
    }

    .tabs {
      display: none;
    }
  }
</style>
