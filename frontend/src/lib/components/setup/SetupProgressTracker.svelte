<script lang="ts">
  export interface SetupStep {
    id: number;
    title: string;
    label: string;
  }

  interface Props {
    steps: SetupStep[];
    currentStep: number;
    allowJumpAhead?: boolean;
    onStepClick?: (step: number) => void;
  }

  let { steps, currentStep, allowJumpAhead = false, onStepClick }: Props = $props();

  const progress = $derived(steps.length > 1 ? currentStep / (steps.length - 1) : 0);
</script>

<!-- Lucian UX/UI Prompt #042 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#042 -->
<ol class="progress-tracker" aria-label="Setup progress" style:--p={progress}>
  <li class="progress-line" aria-hidden="true"><i></i></li>
  {#each steps as step, i (step.id)}
    {@const clickable = allowJumpAhead ? currentStep !== i : currentStep > i}
    <li
      class="step-indicator"
      class:active={currentStep === i}
      class:complete={currentStep > i}
      class:jumpable={clickable}
      aria-current={currentStep === i ? 'step' : undefined}
    >
      <button
        class="step-dot"
        type="button"
        tabindex={clickable ? 0 : -1}
        aria-label={`Step ${i + 1}, ${step.title}${currentStep > i ? ', done. Press to go back' : currentStep === i ? ', current step' : allowJumpAhead ? ', press to jump to step' : ''}`}
        aria-current={currentStep === i ? 'step' : undefined}
        disabled={!clickable}
        onclick={() => onStepClick?.(i)}
      >
        {#if currentStep > i}
          <svg class="step-check" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M3.5 8.4l3 3 6-6.4" />
          </svg>
        {:else}
          <span class="step-num">{i + 1}</span>
        {/if}
      </button>
      <div class="step-meta">
        <span class="step-label">{step.label}</span>
        <span class="step-title">{step.title}</span>
      </div>
    </li>
  {/each}
</ol>

<style>
  .progress-tracker {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 1.15rem;
    margin: 0 0 2.25rem;
    padding: 0;
    justify-content: center;
  }

  .step-indicator {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.6rem;
    text-align: center;
    position: relative;
    list-style: none;
    min-width: 72px;
  }

  .step-dot {
    width: 44px;
    height: 44px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-hover);
    border: 2px solid var(--cui-glass-border);
    display: flex;
    align-items: center;
    justify-content: center;
    /* #042: springy current step, check draw-in */
    transition:
      box-shadow var(--cui-duration-slow) var(--cui-ease-standard),
      background-color var(--cui-duration-slow) var(--cui-ease-standard),
      color var(--cui-duration-slow) var(--cui-ease-standard),
      transform 0.45s cubic-bezier(0.34, 1.45, 0.64, 1);
    position: relative;
    z-index: 2;
    padding: 0;
    cursor: default;
    font: inherit;
  }

  .step-indicator.jumpable .step-dot {
    cursor: pointer;
  }

  .step-indicator.complete .step-dot {
    background: color-mix(in srgb, var(--cui-secondary) 12%, var(--cui-surface-1));
    border-color: var(--cui-secondary);
  }

  .step-indicator.active .step-dot {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-primary) 22%, var(--cui-surface-1)),
      color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-1))
    );
    border-color: var(--cui-primary);
    box-shadow:
      0 0 0 5px color-mix(in srgb, var(--cui-primary) 12%, transparent),
      var(--cui-glow-primary-strong);
    transform: scale(1.08);
    color: var(--cui-primary);
  }

  .step-dot:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }

  .step-check {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: var(--cui-secondary);
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 16;
    stroke-dashoffset: 0;
    animation: step-check-in var(--cui-duration-slow) var(--cui-ease-emphasized) 0.1s both;
  }

  @keyframes step-check-in {
    from {
      stroke-dashoffset: 16;
    }
    to {
      stroke-dashoffset: 0;
    }
  }

  .step-num {
    font-family: var(--cui-font-mono);
    font-size: 0.98rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .step-indicator.active .step-num {
    color: var(--cui-primary);
  }

  /* #042: one continuous progress line filling behind the dots */
  .progress-line {
    position: absolute;
    left: 7%;
    right: 7%;
    top: 21px;
    height: 2px;
    background: var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    z-index: 1;
    list-style: none;
  }

  .progress-line i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--cui-primary), var(--cui-secondary));
    transform: scaleX(var(--p, 0));
    transform-origin: 0 50%;
    transition: transform var(--cui-duration-glacial) var(--cui-ease-emphasized);
  }

  .step-meta {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .step-label {
    font-family: var(--cui-font-mono);
    font-size: 0.6rem;
    font-weight: 700;
    color: var(--cui-text-tertiary);
    letter-spacing: 0.13em;
    transition: color var(--cui-duration-base) var(--cui-ease-standard);
  }

  .step-indicator.active .step-label {
    color: var(--cui-primary);
  }

  .step-title {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    transition: color var(--cui-duration-base) var(--cui-ease-standard);
  }

  .step-indicator.active .step-title {
    color: var(--cui-text-primary);
  }

  @media (max-width: 768px) {
    .progress-tracker {
      flex-wrap: wrap;
      gap: 0.85rem;
      margin-bottom: 1.5rem;
    }
    .progress-line {
      display: none;
    }
    .step-indicator {
      min-width: 64px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .step-dot,
    .step-check,
    .progress-line i {
      animation: none !important;
      transition-duration: 0.01ms !important;
    }
  }
</style>
