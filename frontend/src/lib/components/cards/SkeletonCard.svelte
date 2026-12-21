<!-- Lucian UX/UI Prompt #079 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#079 -->
<script lang="ts">
  interface Props {
    mode?: 'poster' | 'banner';
    count?: number;
  }

  let { mode = 'poster', count = 1 }: Props = $props();

  // Safety: Ensure count is always a valid positive integer
  const safeCount = $derived(Math.max(0, Math.floor(count || 1)));
</script>

{#each Array.from({ length: safeCount }, (_, idx) => idx) as i (i)}
  <div
    class="skeleton-card u079 mode-{mode}"
    aria-hidden="true"
    style="--card-sx: {(i % 5) * -190}px; --card-d: {i * 45}ms"
  >
    <div class="skeleton-image u079-sk" style="--sx: var(--card-sx); --d: 0ms"></div>
    <div class="skeleton-halftone"></div>
    <div class="skeleton-content">
      <div
        class="skeleton-title u079-sk"
        style="--sx: calc(var(--card-sx) - 16px); --d: 60ms"
      ></div>
      <div class="skeleton-meta">
        <div
          class="skeleton-rating u079-sk"
          style="--sx: calc(var(--card-sx) - 16px); --d: 110ms"
        ></div>
        <div
          class="skeleton-year u079-sk"
          style="--sx: calc(var(--card-sx) - 74px); --d: 150ms"
        ></div>
      </div>
    </div>
  </div>
{/each}

<style>
  .skeleton-card {
    position: relative;
    border-radius: var(--cui-radius-md);
    overflow: hidden;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .skeleton-card.mode-poster {
    aspect-ratio: var(--poster-ratio, 2 / 3);
  }

  .skeleton-card.mode-banner {
    aspect-ratio: 16/9;
  }

  .u079-sk {
    background:
      linear-gradient(
          100deg,
          transparent 28%,
          color-mix(in srgb, var(--cui-primary) 11%, var(--cui-surface-3)) 45%,
          transparent 62%
        )
        var(--sx, 0px) 0 / 700px 100% no-repeat,
      var(--cui-surface-3);
    animation: u079-shine 1.6s linear infinite;
    animation-delay: var(--d, 0ms);
  }

  @keyframes u079-shine {
    from {
      background-position:
        calc(var(--sx, 0px) - 700px) 0,
        0 0;
    }
    to {
      background-position:
        calc(var(--sx, 0px) + 700px) 0,
        0 0;
    }
  }

  .skeleton-image {
    position: absolute;
    inset: 0;
  }

  .skeleton-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to top, black 0%, transparent 72%);
    -webkit-mask-image: linear-gradient(to top, black 0%, transparent 72%);
  }

  .skeleton-content {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    padding: 1rem;
    background: linear-gradient(
      to top,
      color-mix(in srgb, var(--cui-surface-0) 88%, transparent) 0%,
      transparent 100%
    );
  }

  .skeleton-title {
    width: 78%;
    height: 14px;
    border-radius: var(--cui-radius-md);
    margin-bottom: 0.55rem;
  }

  .skeleton-meta {
    display: flex;
    gap: 0.5rem;
  }

  .skeleton-rating {
    width: 52px;
    height: 11px;
    border-radius: var(--cui-radius-md);
  }

  .skeleton-year {
    width: 42px;
    height: 11px;
    border-radius: var(--cui-radius-md);
  }

  @media (prefers-reduced-motion: reduce) {
    .u079-sk {
      animation: none;
    }
  }
</style>
