<!-- Lucian UX/UI Prompt #079 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#079 -->
<!-- Lucian UX/UI Prompt #439 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#439 -->
<script lang="ts">
  interface Props {
    aspect?: 'poster' | 'banner';
    /** Legacy alias for aspect. */
    mode?: 'poster' | 'banner';
    count?: number;
  }

  let { aspect, mode = 'poster', count = 1 }: Props = $props();

  const resolvedAspect = $derived(aspect ?? mode);
  const safeCount = $derived(Math.max(0, Math.floor(count || 1)));
</script>

{#each Array.from({ length: safeCount }, (_, idx) => idx) as i (i)}
  <div class="cui-skeleton-card mode-{resolvedAspect}" aria-hidden="true">
    <span class="cui-sk-shine"></span>
  </div>
{/each}

<style>
  .cui-skeleton-card {
    position: relative;
    width: 100%;
    aspect-ratio: 2 / 3;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card);
    background: var(--cui-surface-2);
    overflow: hidden;
  }
  .cui-skeleton-card.mode-banner {
    aspect-ratio: 16 / 9;
  }
  .cui-sk-shine {
    position: absolute;
    inset: 0;
    background: linear-gradient(
        100deg,
        transparent 28%,
        color-mix(in srgb, var(--cui-surface-3), var(--cui-text-primary) 7%) 45%,
        transparent 62%
      )
      0 0 / 700px 100% no-repeat;
  }
  @media (prefers-reduced-motion: no-preference) {
    .cui-sk-shine {
      animation: cui-sk-sweep 1.6s linear infinite;
    }
  }
  @keyframes cui-sk-sweep {
    from {
      background-position: -700px 0;
    }
    to {
      background-position: 700px 0;
    }
  }
  @media (max-width: 768px) {
    .cui-skeleton-card.mode-poster {
      aspect-ratio: 16 / 10;
    }
  }
</style>
