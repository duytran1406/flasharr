<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<script lang="ts">
  import { onMount } from 'svelte';

  let { active }: { active: string } = $props();
  let thumb: HTMLSpanElement;
  let previous: HTMLElement | null = null;
  let panelMotion: Animation[] = [];

  // #416: move only a newly selected panel, never a filtered list or the whole page.
  function revealPanel(tab: HTMLElement, rightward: boolean) {
    const id = tab.getAttribute('aria-controls');
    if (!id || id === previous?.getAttribute('aria-controls')) return;
    const panel = document.getElementById(id);
    if (panel?.getAttribute('role') !== 'tabpanel') return;
    panelMotion = [
      panel.animate(
        [{ transform: `translateX(${rightward ? 22 : -22}px)` }, { transform: 'none' }],
        { duration: 600, delay: 40, easing: 'cubic-bezier(.3,1.3,.45,1)', fill: 'backwards' },
      ),
      panel.animate([{ opacity: 0 }, { opacity: 1 }], {
        duration: 350,
        delay: 60,
        easing: getComputedStyle(tab).getPropertyValue('--ux-ease').trim(),
        fill: 'backwards',
      }),
    ];
  }

  function align(animate: boolean) {
    const track = thumb.parentElement!;
    const tab = track.querySelector<HTMLElement>(
      '[role="tab"][aria-selected="true"], [aria-current="page"]',
    );
    thumb.hidden = !tab;
    if (!tab) {
      previous = null;
      return;
    }
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const rightward = !!previous && tab.offsetLeft > previous.offsetLeft;
    if (animate && !reduced && previous && track.clientWidth) revealPanel(tab, rightward);
    thumb.style.transitionDuration =
      !previous || !animate || reduced ? '0s' : rightward ? '.62s, .38s' : '.38s, .62s';
    thumb.style.top = `${tab.offsetTop}px`;
    thumb.style.height = `${tab.offsetHeight}px`;
    thumb.style.left = `${tab.offsetLeft}px`;
    thumb.style.right = `${track.clientWidth - tab.offsetLeft - tab.offsetWidth}px`;
    if (track.scrollWidth > track.clientWidth) {
      const start = tab.offsetLeft;
      const end = start + tab.offsetWidth;
      const inset = Math.min(28, Math.max(0, (track.clientWidth - tab.offsetWidth) / 2));
      if (start < track.scrollLeft + inset) track.scrollLeft = start - inset;
      else if (end > track.scrollLeft + track.clientWidth - inset)
        track.scrollLeft = end + inset - track.clientWidth;
    }
    previous = tab;
  }

  $effect(() => {
    void active;
    align(true);
    return () => {
      for (const animation of panelMotion) animation.cancel();
      panelMotion = [];
    };
  });

  onMount(() => {
    const track = thumb.parentElement!;
    const tabs = () => [...track.querySelectorAll<HTMLButtonElement>('[role="tab"]')];
    function navigate(event: KeyboardEvent) {
      if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
      const items = tabs().filter(
        (tab) => !tab.matches(':disabled, [aria-disabled="true"], [hidden]'),
      );
      const index = items.indexOf(event.target as HTMLButtonElement);
      if (index < 0) return;
      const next =
        event.key === 'ArrowRight'
          ? index + 1
          : event.key === 'ArrowLeft'
            ? index - 1
            : event.key === 'Home'
              ? 0
              : event.key === 'End'
                ? items.length - 1
                : null;
      if (next === null) return;
      event.preventDefault();
      const target = items[(next + items.length) % items.length];
      target.focus({ preventScroll: true });
      if (target !== previous) target.click();
    }
    const observer = new ResizeObserver(() => align(false));
    function observeTabs() {
      observer.disconnect();
      observer.observe(track);
      for (const tab of track.querySelectorAll<HTMLElement>('[role="tab"], a[href]')) {
        observer.observe(tab);
      }
    }
    const changes = new MutationObserver(observeTabs);
    changes.observe(track, { childList: true });
    observeTabs();
    track.addEventListener('keydown', navigate);
    return () => {
      changes.disconnect();
      observer.disconnect();
      track.removeEventListener('keydown', navigate);
    };
  });
</script>

<span class="u416-th" aria-hidden="true" bind:this={thumb}></span>

<style>
  /* Leading edge lands first. The trailing edge catches up on the same rail. */
  .u416-th {
    position: absolute;
    z-index: 0;
    box-sizing: border-box;
    border: 1px solid var(--cui-control-selected-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--cui-control-selected-border) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--cui-control-selected-border) 0 5.5px, transparent 5.8px),
      var(--cui-control-selected);
    background-origin: border-box;
    box-shadow: var(--cui-control-shadow);
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 28%, transparent));
    pointer-events: none;
    transition-property: left, right;
    transition-timing-function: cubic-bezier(0.3, 1.25, 0.45, 1);
  }

  @media (forced-colors: active) {
    .u416-th {
      background: Highlight;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u416-th {
      transition: none;
    }
  }
</style>
