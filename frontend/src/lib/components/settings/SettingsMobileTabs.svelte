<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<!-- Lucian UX/UI Prompt #027 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#027 -->
<script lang="ts">
  import { Search, X } from 'lucide-svelte';
  import ShellIcon from '$lib/components/layout/ShellIcon.svelte';
  import { onDestroy, tick } from 'svelte';
  import TabIndicator from '$lib/components/ui/TabIndicator.svelte';
  import { SETTINGS_TABS, type SettingsTabId } from './settingsTabs';
  import {
    DEFAULT_RECENT_QUERIES,
    filterSettingsSearch,
    splitHighlightSegments,
    type SettingsSearchTarget,
  } from './settingsSearchIndex';

  interface Props {
    active: SettingsTabId | null;
    onSelect?: (tab: SettingsTabId) => void;
    onNavigate?: (target: SettingsSearchTarget) => void;
  }

  let { active, onSelect, onNavigate }: Props = $props();

  const listboxId = $props.id();

  let rootEl = $state<HTMLDivElement | undefined>();
  let barEl = $state<HTMLDivElement | undefined>();
  let searchTriggerEl = $state<HTMLButtonElement | undefined>();
  let searchInputEl = $state<HTMLInputElement | undefined>();

  let fadeStart = $state(false);
  let fadeEnd = $state(false);

  // Lucian #027 expanding search state
  let searchOpen = $state(false);
  let query = $state('');
  let activeIndex = $state(0);
  let recentQueries = $state<string[]>([...DEFAULT_RECENT_QUERIES]);
  let focusTimer: ReturnType<typeof setTimeout> | null = null;

  const focusableTabId = $derived(active ?? SETTINGS_TABS[0].id);
  const results = $derived(filterSettingsSearch(query, 6));
  const clampedActiveIndex = $derived(
    results.length === 0 ? -1 : Math.min(Math.max(0, activeIndex), results.length - 1),
  );
  const activeDescendant = $derived(
    searchOpen && clampedActiveIndex >= 0 ? `${listboxId}-opt-${clampedActiveIndex}` : undefined,
  );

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

  function handleTabKeydown(event: KeyboardEvent, index: number) {
    let nextIndex = -1;
    if (event.key === 'ArrowRight') nextIndex = (index + 1) % SETTINGS_TABS.length;
    else if (event.key === 'ArrowLeft')
      nextIndex = (index - 1 + SETTINGS_TABS.length) % SETTINGS_TABS.length;
    else if (event.key === 'Home') nextIndex = 0;
    else if (event.key === 'End') nextIndex = SETTINGS_TABS.length - 1;
    if (nextIndex < 0) return;
    event.preventDefault();
    const target = SETTINGS_TABS[nextIndex];
    onSelect?.(target.id);
    tick().then(() => document.getElementById(`settings-tab-${target.id}`)?.focus());
  }

  function openSearch() {
    searchOpen = true;
    activeIndex = 0;
    if (focusTimer) clearTimeout(focusTimer);
    focusTimer = setTimeout(() => {
      focusTimer = null;
      searchInputEl?.focus();
    }, 120);
  }

  function closeSearch(restoreFocus = true) {
    if (focusTimer) {
      clearTimeout(focusTimer);
      focusTimer = null;
    }
    searchOpen = false;
    query = '';
    activeIndex = 0;
    if (restoreFocus) {
      tick().then(() => searchTriggerEl?.focus());
    }
  }

  function rememberQuery(value: string) {
    const trimmed = value.trim();
    if (!trimmed) return;
    recentQueries = [
      trimmed,
      ...recentQueries.filter((item) => item.toLowerCase() !== trimmed.toLowerCase()),
    ].slice(0, 4);
  }

  function selectResult(target: SettingsSearchTarget) {
    rememberQuery(query || target.tabLabel);
    closeSearch(false);
    if (onNavigate) {
      onNavigate(target);
    } else if (target.tab !== 'migration') {
      onSelect?.(target.tab);
    }
  }

  function applyRecentQuery(value: string) {
    query = value;
    activeIndex = 0;
    searchInputEl?.focus();
  }

  function handleSearchKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      closeSearch(true);
    } else if (event.key === 'ArrowDown' && results.length > 0) {
      event.preventDefault();
      activeIndex = (clampedActiveIndex + 1) % results.length;
    } else if (event.key === 'ArrowUp' && results.length > 0) {
      event.preventDefault();
      activeIndex = (clampedActiveIndex - 1 + results.length) % results.length;
    } else if (
      event.key === 'Enter' &&
      clampedActiveIndex >= 0 &&
      !event.isComposing &&
      results[clampedActiveIndex]
    ) {
      event.preventDefault();
      selectResult(results[clampedActiveIndex]);
    }
  }

  function handleWindowClick(event: MouseEvent) {
    if (!searchOpen || !rootEl) return;
    if (!rootEl.contains(event.target as Node | null)) {
      closeSearch(false);
    }
  }

  $effect(() => {
    const currentActive = active;
    if (!barEl) return;
    tick().then(() => {
      if (currentActive) {
        const activeBtn = document.getElementById(`settings-tab-${currentActive}`);
        activeBtn?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      }
      updateFade();
    });
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(updateFade);
    ro.observe(barEl);
    return () => ro.disconnect();
  });

  onDestroy(() => {
    if (focusTimer) clearTimeout(focusTimer);
  });
</script>

<svelte:window onclick={handleWindowClick} />

<div class="ux u027 settings-nav-shell" class:is-open={searchOpen} bind:this={rootEl}>
  <div class="u027-bar">
    <div
      class="u027-nav cui-tabs settings-tab-bar"
      class:fade-start={fadeStart}
      class:fade-end={fadeEnd}
      role="tablist"
      aria-label="Settings sections"
      inert={searchOpen ? true : undefined}
      bind:this={barEl}
      onscroll={updateFade}
    >
      <TabIndicator active={active ?? ''} />
      {#each SETTINGS_TABS as tab, index (tab.id)}
        <button
          id={`settings-tab-${tab.id}`}
          type="button"
          class="toggle-btn settings-tab-btn"
          class:active={active === tab.id}
          role="tab"
          aria-selected={active === tab.id}
          aria-controls={`settings-tabpanel-${tab.id}`}
          tabindex={focusableTabId === tab.id ? 0 : -1}
          onclick={() => onSelect?.(tab.id)}
          onkeydown={(event) => handleTabKeydown(event, index)}
        >
          <ShellIcon name={tab.icon} size={18} />
          <span>{tab.label}</span>
        </button>
      {/each}
    </div>

    <div class="u027-field">
      <button
        bind:this={searchTriggerEl}
        class="u027-go"
        type="button"
        aria-label="Search settings"
        aria-expanded={searchOpen}
        onclick={() => (searchOpen ? searchInputEl?.focus() : openSearch())}
      >
        <Search size={15} aria-hidden="true" />
        <span class="u027-go-label">Search settings…</span>
      </button>
      <input
        bind:this={searchInputEl}
        bind:value={query}
        class="u027-in"
        type="text"
        role="combobox"
        aria-label="Search settings"
        aria-expanded={searchOpen}
        aria-autocomplete="list"
        aria-controls={listboxId}
        aria-activedescendant={activeDescendant}
        placeholder="Search settings, providers, dubbing…"
        tabindex={searchOpen ? 0 : -1}
        autocomplete="off"
        oninput={() => (activeIndex = 0)}
        onkeydown={handleSearchKeydown}
      />
      <button
        class="u027-x"
        type="button"
        aria-label="Close settings search"
        tabindex={searchOpen ? 0 : -1}
        onclick={() => closeSearch(true)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  </div>

  <div class="u027-pop" aria-hidden={!searchOpen}>
    <p class="u027-sec">Recent</p>
    <div class="u027-recent">
      {#each recentQueries as recent (recent)}
        <button type="button" onclick={() => applyRecentQuery(recent)}>{recent}</button>
      {/each}
    </div>

    <p class="u027-sec">{query.trim() ? 'Matching sections' : 'Quick jump'}</p>
    <ul id={listboxId} class="u027-list" role="listbox" aria-label="Settings search results">
      {#each results as item, i (item.id)}
        <li
          class="u027-opt"
          role="option"
          id={`${listboxId}-opt-${i}`}
          aria-selected={i === clampedActiveIndex}
          style={`transition-delay:${i * 40}ms`}
          onpointerenter={() => (activeIndex = i)}
        >
          <button type="button" class="u027-opt-btn" onclick={() => selectResult(item)}>
            <i style={`--c:${item.accent}`} aria-hidden="true"></i>
            <span class="u027-opt-copy">
              <b>
                {#each splitHighlightSegments(item.title, query) as seg, sIdx (sIdx)}
                  {#if seg.match}<mark>{seg.text}</mark>{:else}{seg.text}{/if}
                {/each}
              </b>
              <small>{item.tabLabel} · {item.description}</small>
            </span>
          </button>
        </li>
      {:else}
        <li class="u027-empty">No settings found for ‘{query.trim()}’</li>
      {/each}
    </ul>
  </div>
</div>

<style>
  .settings-nav-shell {
    position: relative;
    width: 100%;
    flex-shrink: 0;
    z-index: var(--cui-z-raised);
  }

  .u027-bar {
    position: relative;
    width: 100%;
    min-height: 52px;
    display: flex;
    align-items: center;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-card, 8px);
    background: var(--cui-surface-1);
    box-shadow: none;
    overflow: hidden;
  }

  .u027-nav {
    width: 100%;
    border: 0;
    background: transparent;
    box-shadow: none;
    clip-path: none;
    padding: 5px 228px 5px 6px;
    transition:
      opacity 0.22s var(--ux-ease),
      transform 0.4s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .u027.is-open .u027-nav {
    opacity: 0;
    transform: translateX(-20px);
    pointer-events: none;
  }

  .settings-tab-bar {
    display: flex;
    align-items: center;
    width: 100%;
    max-width: 100%;
    flex-shrink: 0;
    gap: 4px;
    overflow-x: auto;
    scrollbar-width: none;
    scroll-padding-inline: 24px;
  }

  .settings-tab-bar::-webkit-scrollbar {
    display: none;
  }

  .settings-tab-btn {
    min-height: 38px;
    padding-inline: 14px;
    gap: 7px;
    border-radius: var(--cui-radius-tag, 6px);
    min-width: max-content;
    font-size: var(--cui-text-sm);
    font-weight: 500;
    transition:
      color 0.18s var(--ux-ease),
      background-color 0.18s var(--ux-ease);
  }

  .settings-tab-btn:hover {
    background: var(--cui-surface-hover);
  }

  .settings-tab-btn:focus-visible {
    outline-offset: -2px;
  }

  .settings-tab-bar.fade-end:not(.fade-start) {
    mask-image: linear-gradient(to right, black 0%, black calc(100% - 24px), transparent 100%);
    -webkit-mask-image: linear-gradient(
      to right,
      black 0%,
      black calc(100% - 24px),
      transparent 100%
    );
  }

  .settings-tab-bar.fade-start:not(.fade-end) {
    mask-image: linear-gradient(to right, transparent 0%, black 24px, black 100%);
    -webkit-mask-image: linear-gradient(to right, transparent 0%, black 24px, black 100%);
  }

  .settings-tab-bar.fade-start.fade-end {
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

  .u027-field {
    position: absolute;
    right: 8px;
    top: 50%;
    transform: translateY(-50%);
    height: 36px;
    width: 210px;
    border-radius: var(--cui-radius-tag, 6px);
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-line);
    overflow: hidden;
    transition:
      width 0.42s cubic-bezier(0.22, 1, 0.36, 1),
      background-color 0.25s var(--ux-ease),
      border-color 0.25s var(--ux-ease),
      box-shadow 0.25s var(--ux-ease);
  }

  .u027-field:hover {
    border-color: var(--cui-line-strong);
  }

  .u027.is-open .u027-field {
    width: calc(100% - 16px);
    background: var(--cui-surface-0);
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 22%, transparent);
  }

  .u027-go {
    position: absolute;
    left: 0;
    top: 0;
    width: 100%;
    height: 34px;
    border: 0;
    padding: 0 12px;
    background: none;
    color: var(--cui-text-tertiary);
    display: inline-flex;
    align-items: center;
    justify-content: flex-start;
    gap: 8px;
    font-size: var(--cui-text-xs);
    cursor: pointer;
    z-index: 1;
    transition: color 0.18s var(--ux-ease);
  }

  .u027.is-open .u027-go {
    width: 38px;
    justify-content: center;
    padding: 0;
    color: var(--cui-primary);
  }

  .u027-go-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .u027.is-open .u027-go-label {
    display: none;
  }

  .u027-go:hover {
    color: var(--cui-text-primary);
  }

  .u027-go:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .u027-in {
    position: absolute;
    left: 40px;
    right: 40px;
    top: 0;
    height: 34px;
    border: 0;
    outline: 0;
    background: none;
    padding: 0 4px;
    font-size: var(--cui-text-sm);
    color: var(--ux-ink);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.24s var(--ux-ease) 0.1s;
  }

  .u027-in::placeholder {
    color: var(--ux-ink-3);
  }

  .u027-in:focus-visible {
    outline: none;
  }

  .u027.is-open .u027-in {
    opacity: 1;
    pointer-events: auto;
  }

  .u027-x {
    position: absolute;
    right: 3px;
    top: 3px;
    width: 28px;
    height: 28px;
    border: 0;
    padding: 0;
    border-radius: var(--cui-radius-badge, 4px);
    background: var(--cui-surface-2);
    color: var(--ux-ink-2);
    display: grid;
    place-items: center;
    cursor: pointer;
    opacity: 0;
    transform: scale(0.75);
    transition:
      opacity 0.2s,
      color 0.18s var(--ux-ease),
      background-color 0.18s var(--ux-ease),
      transform 0.35s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .u027.is-open .u027-x {
    opacity: 1;
    transform: none;
  }

  .u027-x:hover {
    color: var(--ux-ink);
    background: var(--ux-surface-3);
  }

  .u027-x:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
  }

  .u027-pop {
    position: absolute;
    left: 0;
    right: 0;
    top: calc(100% + 8px);
    padding: 14px 12px 12px;
    border-radius: var(--cui-radius-card, 8px);
    border: 1px solid var(--cui-line-strong);
    background: var(--cui-surface-1);
    box-shadow: 0 24px 54px -20px color-mix(in srgb, #000000 76%, transparent);
    transform-origin: 94% 0;
    opacity: 0;
    transform: translateY(-6px) scale(0.985);
    pointer-events: none;
    visibility: hidden;
    z-index: var(--cui-z-dropdown);
    transition:
      opacity 0.2s var(--ux-ease),
      transform 0.32s cubic-bezier(0.22, 1, 0.36, 1),
      visibility 0s 0.32s;
  }

  .u027.is-open .u027-pop {
    opacity: 1;
    transform: none;
    pointer-events: auto;
    visibility: visible;
    transition:
      opacity 0.22s var(--ux-ease) 0.06s,
      transform 0.34s cubic-bezier(0.22, 1, 0.36, 1) 0.06s;
  }

  .u027-sec {
    margin: 0 8px 8px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--cui-text-tertiary);
  }

  .u027-recent {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin: 0 6px 12px;
  }

  .u027-recent button {
    height: 28px;
    padding: 0 11px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-tag, 6px);
    background: var(--cui-surface-2);
    font-size: 0.78125rem;
    font-weight: 500;
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color 0.18s var(--ux-ease),
      border-color 0.18s var(--ux-ease),
      background-color 0.18s var(--ux-ease);
  }

  .u027-recent button:hover {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-line));
  }

  .u027-recent button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .u027-list {
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: min(320px, 46dvh);
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
  }

  .u027-opt {
    opacity: 0;
    transform: translateY(4px);
    border-radius: var(--cui-radius-tag, 6px);
    transition:
      background-color 0.16s var(--ux-ease),
      opacity 0.22s var(--ux-ease),
      transform 0.3s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .u027.is-open .u027-opt {
    opacity: 1;
    transform: none;
  }

  .u027-opt[aria-selected='true'] {
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }

  .u027-opt-btn {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 10px;
    border: 0;
    background: none;
    text-align: left;
    color: inherit;
    cursor: pointer;
  }

  .u027-opt-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .u027-opt-btn i {
    width: 28px;
    height: 28px;
    flex: none;
    border-radius: var(--cui-radius-tag, 6px);
    background: var(--c);
  }

  .u027-opt-copy {
    min-width: 0;
    flex: 1;
  }

  .u027-opt-copy b {
    display: block;
    font-size: 14px;
    font-weight: 650;
    color: var(--ux-ink);
  }

  .u027-opt-copy b mark {
    background: none;
    color: var(--ux-accent);
    font-weight: 800;
  }

  .u027-opt-copy small {
    display: block;
    font-size: 12px;
    color: var(--ux-ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .u027-empty {
    padding: 24px 8px;
    text-align: center;
    font-size: 14px;
    color: var(--ux-ink-3);
  }

  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .settings-nav-shell {
      position: sticky;
      top: 0;
    }

    .settings-tab-btn {
      min-height: var(--cui-touch-min);
    }

    .u027-in {
      font-size: var(--cui-text-base);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u027-nav,
    .u027-field,
    .u027-in,
    .u027-x,
    .u027-pop,
    .u027-opt,
    .settings-tab-btn {
      transition: none;
    }
  }
</style>
