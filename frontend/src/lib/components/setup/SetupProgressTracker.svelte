<!-- Lucian UX/UI Prompt #042 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#042 -->
<script lang="ts">
  export interface SetupStep {
    id: number;
    title: string;
  }

  interface Props {
    steps: SetupStep[];
    currentStep: number;
    allowJumpAhead?: boolean;
    disabled?: boolean;
    onStepClick?: (step: number) => void;
  }

  let {
    steps,
    currentStep,
    allowJumpAhead = false,
    disabled = false,
    onStepClick,
  }: Props = $props();

  const progress = $derived(steps.length > 1 ? currentStep / (steps.length - 1) : 0);
</script>

<ol
  class="progress-tracker"
  aria-label="Setup progress"
  style:--p={progress}
  style:--count={Math.max(1, steps.length)}
>
  <li class="progress-line" aria-hidden="true"><i></i></li>
  {#each steps as step, i (step.id)}
    {@const clickable = allowJumpAhead ? currentStep !== i : currentStep > i}
    <li class="step-indicator" class:active={currentStep === i} class:complete={currentStep > i}>
      <button
        class="step-dot"
        type="button"
        aria-label={`Step ${i + 1}, ${step.title}${currentStep > i ? ', done. Press to go back' : currentStep === i ? ', current step' : allowJumpAhead ? ', press to jump to step' : ''}`}
        aria-current={currentStep === i ? 'step' : undefined}
        disabled={disabled || !clickable}
        onclick={() => onStepClick?.(i)}
      >
        <span class="marker" aria-hidden="true">
          <span class="number">{i + 1}</span>
          <svg viewBox="0 0 16 16">
            <path d="M3.5 8.4l3 3 6-6.4" />
          </svg>
        </span>
        <span>{step.title}</span>
      </button>
    </li>
  {/each}
</ol>

<style>
  .progress-tracker {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--count), minmax(0, 1fr));
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .progress-line {
    position: absolute;
    inset-inline: calc(50% / var(--count));
    top: calc(var(--cui-touch-min) / 2 - 1px);
    height: 2px;
    background: var(--cui-line);
    pointer-events: none;
  }

  .progress-line i {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, var(--cui-secondary), var(--cui-primary));
    transform: scaleX(var(--p));
    transform-origin: left;
    transition: transform 600ms var(--ux-ease);
  }

  .step-dot {
    position: relative;
    display: grid;
    justify-items: center;
    gap: var(--cui-space-sm);
    width: 100%;
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-sm)/1.4 var(--cui-font-body);
    background: none;
    border: 0;
    cursor: pointer;
    transition: color var(--cui-duration-fast) var(--ux-ease);
  }

  .step-dot:disabled {
    cursor: default;
    opacity: 1;
  }

  .marker {
    display: grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-2);
    border: 2px solid var(--cui-line-strong);
    font: 700 var(--cui-text-base)/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    transition:
      border-color var(--cui-duration-fast) var(--ux-ease),
      background-color var(--cui-duration-base) var(--ux-ease),
      transform var(--cui-duration-slow) var(--ux-spring);
  }

  .active .step-dot {
    color: var(--cui-primary);
  }

  .active .marker {
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-0));
    border-color: currentColor;
    box-shadow: var(--cui-glow-primary);
    transform: scale(1.08);
  }

  .complete .marker {
    background: color-mix(in srgb, var(--cui-secondary) 12%, var(--cui-surface-0));
    color: var(--cui-secondary);
    border-color: currentColor;
  }

  .marker > * {
    grid-area: 1 / 1;
    transition: opacity var(--cui-duration-fast) var(--ux-ease);
  }

  .marker svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 16;
    stroke-dashoffset: 16;
    opacity: 0;
    transition: stroke-dashoffset var(--cui-duration-slow) var(--ux-ease);
  }

  .complete .number {
    opacity: 0;
  }

  .complete svg {
    opacity: 1;
    stroke-dashoffset: 0;
  }

  @media (hover: hover) {
    .step-dot:enabled:hover {
      color: var(--cui-text-primary);
    }

    .step-dot:enabled:hover .marker {
      border-color: var(--cui-primary);
    }
  }

  .step-dot:enabled:active .marker {
    transform: scale(0.96);
    transition-duration: var(--cui-duration-instant);
  }

  @media (max-width: 768px) {
    .progress-tracker {
      grid-template-columns: repeat(3, 1fr);
      row-gap: var(--cui-space-xs);
    }

    .progress-line {
      display: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .marker,
    .marker > *,
    .progress-line i {
      transition: none;
    }
  }
</style>
