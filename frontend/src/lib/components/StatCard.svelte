<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    value: string | number;
    subtitle?: string;
    icon?: Snippet;
    color?: 'blue' | 'green' | 'yellow' | 'purple' | 'cyan';
  }

  let { title, value, subtitle, icon, color = 'cyan' }: Props = $props();

  const accentMap: Record<NonNullable<Props['color']>, string> = {
    blue: 'var(--cui-info)',
    green: 'var(--cui-secondary)',
    yellow: 'var(--cui-gold)',
    purple: 'var(--cui-accent)',
    cyan: 'var(--cui-primary)',
  };
</script>

<div class="stat-card" style="--stat-accent: {accentMap[color]};">
  <div class="stat-card__row">
    <div class="stat-card__body">
      <p class="stat-card__title">{title}</p>
      <p class="stat-card__value">{value}</p>
      {#if subtitle}
        <p class="stat-card__subtitle">{subtitle}</p>
      {/if}
    </div>
    {#if icon}
      <div class="stat-card__icon">
        {@render icon()}
      </div>
    {/if}
  </div>
</div>

<style>
  .stat-card {
    position: relative;
    padding: var(--cui-space-lg);
    background: var(--cui-glass);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border: 1px solid color-mix(in srgb, var(--stat-accent) 22%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      border-color var(--cui-duration-base) var(--cui-ease-standard);
  }

  .stat-card::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--stat-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .stat-card:hover {
    transform: translateY(-2px);
    border-color: color-mix(in srgb, var(--stat-accent) 50%, var(--cui-glass-border));
  }

  .stat-card__row {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .stat-card__body {
    min-width: 0;
  }

  .stat-card__title {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
    margin-bottom: var(--cui-space-xxs);
  }

  .stat-card__value {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-2xl);
    font-weight: 800;
    color: var(--cui-text-primary);
    letter-spacing: -0.02em;
  }

  .stat-card__subtitle {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    margin-top: var(--cui-space-xxs);
  }

  .stat-card__icon {
    width: 44px;
    height: 44px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: color-mix(in srgb, var(--stat-accent) 14%, transparent);
    border: 1px solid color-mix(in srgb, var(--stat-accent) 28%, transparent);
    color: var(--stat-accent);
  }
</style>
