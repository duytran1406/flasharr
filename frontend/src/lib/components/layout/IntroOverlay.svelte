<script lang="ts">
  import { onMount } from 'svelte';
  import { ui } from '$lib/stores/ui.svelte';

  interface Props {
    checkConfig?: () => Promise<string>;
    onComplete?: (destination: string) => void;
  }
  let { checkConfig, onComplete }: Props = $props();

  const TITLE = 'Flasharr';
  const SUBTITLE = 'Fshare × Arr Media Suite';

  // Only cover the time needed to resolve the start route.
  onMount(() => {
    const finish = (dest: string) => {
      onComplete?.(dest);
      ui.finishIntro();
    };

    if (checkConfig) {
      checkConfig()
        .then((dest) => finish(dest))
        .catch(() => finish('/'));
    } else {
      finish('/');
    }
  });
</script>

<div class="intro-overlay" role="status" aria-label="Starting Flasharr">
  <img src="/images/flasharr_logo.png" alt="" class="hero-logo" />
  <div class="title-main">{TITLE}</div>
  <div class="title-sub">{SUBTITLE}</div>
</div>

<style>
  .intro-overlay {
    position: fixed;
    inset: 0;
    z-index: var(--cui-z-modal);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-sm);
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
  }

  .hero-logo {
    width: 96px;
    height: 96px;
    object-fit: contain;
  }

  .title-main {
    font: 400 var(--cui-text-2xl)/1 var(--cui-font-display);
    color: var(--cui-primary);
  }

  .title-sub {
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
  }
</style>
