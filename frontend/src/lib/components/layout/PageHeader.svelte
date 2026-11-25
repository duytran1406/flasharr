<!--
  PageHeader — the single type-safe slot for the shell header.
  Replaces six routes writing innerHTML into #header-dynamic-content.
  Flasharr language: glass chrome, cyan glow on the active element, mono labels.
-->
<script lang="ts">
  import { tick } from 'svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  let wrap: HTMLElement | undefined = $state();
  let thumbLeft = $state(0);
  let thumbRight = $state(0);
  let thumbDuration = $state('0s, 0s');
  let lastIndex = -1;

  $effect(() => {
    const header = $pageHeader;
    void header;
    if (header?.kind !== 'tabs') return;
    const index = header.tabs.findIndex((tab) => tab.id === header.active);
    const first = lastIndex < 0;
    const forward = index >= lastIndex;
    lastIndex = index;
    thumbDuration = first ? '0s, 0s' : forward ? '0.62s, 0.38s' : '0.38s, 0.62s';

    tick().then(() => {
      const btn = wrap?.querySelectorAll<HTMLElement>('.page-header-tab')[index];
      if (!btn || !wrap) return;
      thumbLeft = btn.offsetLeft;
      thumbRight = wrap.clientWidth - btn.offsetLeft - btn.offsetWidth;
    });
  });

  function select(
    id: (
      typeof $pageHeader extends { kind: 'tabs'; tabs: readonly (infer T)[] } ? T : never
    ) extends { id: infer I }
      ? I
      : never,
  ) {
    const header = $pageHeader;
    if (header?.kind === 'tabs') header.onSelect(id as never);
  }
</script>

{#if $pageHeader}
  <div class="page-header" bind:this={wrap}>
    {#if $pageHeader.kind === 'title'}
      <div class="title-group">
        {#if $pageHeader.backHref}
          <a href={$pageHeader.backHref} class="back-link" aria-label="Go back">
            <span class="material-icons" aria-hidden="true">arrow_back</span>
          </a>
        {/if}
        <span
          class="material-icons title-icon"
          style:color={$pageHeader.accent ?? 'var(--cui-primary)'}
          aria-hidden="true">{$pageHeader.icon}</span
        >
        <h1 class="title">{$pageHeader.title}</h1>
      </div>
    {:else}
      <div class="media-toggle page-header-tabs" role="tablist" aria-label="Settings sections">
        <span
          class="u416-th"
          aria-hidden="true"
          style:left={`${thumbLeft}px`}
          style:right={`${thumbRight}px`}
          style:transition-duration={thumbDuration}
        ></span>
        {#each $pageHeader.tabs as tab (tab.id)}
          <button
            type="button"
            class="page-header-tab"
            class:active={$pageHeader.active === tab.id}
            role="tab"
            aria-selected={$pageHeader.active === tab.id}
            tabindex={$pageHeader.active === tab.id ? 0 : -1}
            onclick={() => select(tab.id)}
            onkeydown={(event) => {
              const keys = ['ArrowLeft', 'ArrowRight', 'Home', 'End'];
              if (!keys.includes(event.key)) return;
              event.preventDefault();
              const tabs = $pageHeader?.kind === 'tabs' ? $pageHeader.tabs : [];
              const current = tabs.findIndex((item) => item.id === $pageHeader?.active);
              const next =
                event.key === 'Home'
                  ? 0
                  : event.key === 'End'
                    ? tabs.length - 1
                    : event.key === 'ArrowRight'
                      ? (current + 1) % tabs.length
                      : (current - 1 + tabs.length) % tabs.length;
              const target = tabs[next];
              if (target) select(target.id);
            }}
          >
            <span class="material-icons" aria-hidden="true">{tab.icon}</span>{tab.label}
          </button>
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .page-header {
    display: flex;
    align-items: center;
    flex: 1;
    min-width: 0;
  }

  .title-group {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .title-icon {
    font-size: var(--cui-text-2xl);
    flex: none;
  }

  .title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-primary);
    white-space: nowrap;
  }

  .back-link {
    display: flex;
    align-items: center;
    color: var(--cui-text-tertiary);
    text-decoration: none;
  }

  .back-link:hover {
    color: var(--cui-primary);
  }

  .media-toggle {
    position: relative;
    display: flex;
    gap: 0.15rem;
    padding: 0.2rem;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: 10px;
    box-shadow: inset 0 2px 4px rgba(0, 0, 0, 0.5);
  }

  .u416-th {
    position: absolute;
    top: 0.2rem;
    bottom: 0.2rem;
    border-radius: 8px;
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    box-shadow:
      0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent),
      inset 0 1px color-mix(in srgb, var(--cui-primary) 15%, transparent);
    pointer-events: none;
    transition-property: left, right;
    transition-timing-function: cubic-bezier(0.3, 1.25, 0.45, 1);
  }

  .page-header-tab {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-height: var(--cui-touch-min);
    padding: 0.45rem 1rem;
    border: none;
    border-radius: 8px;
    background: transparent;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    cursor: pointer;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .page-header-tab .material-icons {
    font-size: 1.15rem;
  }

  .page-header-tab:hover {
    color: var(--cui-text-secondary);
  }

  .page-header-tab.active {
    color: var(--cui-primary);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }

  .page-header-tab:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .u416-th {
      transition-duration: 0.01ms !important;
    }
  }
</style>
