<!-- Lucian UX/UI Prompt #083 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#083 -->
<script lang="ts">
  interface Props {
    label: string;
    /** 0–100; leave undefined for indeterminate state. */
    value?: number;
    /** Optional legacy alias (0–100). */
    progress?: number;
    tone?: 'primary' | 'secondary' | 'success' | 'warning' | 'danger';
    state?: string;
    color?: string;
    done?: boolean;
    determinate?: boolean;
    class?: string;
  }

  let {
    label,
    value,
    progress,
    tone = 'primary',
    state = '',
    color,
    done,
    determinate,
    class: cls = '',
  }: Props = $props();

  const raw = $derived(value ?? progress);
  const isDeterminate = $derived(
    determinate ??
      (raw !== undefined &&
        !(
          raw < 0.5 &&
          ['QUEUED', 'WAITING', 'STARTING', 'RESOLVING', 'DOWNLOADING'].includes(
            state.toUpperCase(),
          )
        )),
  );
  const clamped = $derived(
    raw !== undefined && Number.isFinite(raw) ? Math.min(100, Math.max(0, raw)) : 0,
  );
  const resolvedDone = $derived(done ?? state === 'COMPLETED');
  const resolvedColor = $derived(
    color ?? (resolvedDone ? 'var(--cui-success)' : `var(--cui-tone-${tone}-fg)`),
  );
</script>

<span
  class="cui-progress {cls}"
  class:is-det={isDeterminate}
  class:is-done={resolvedDone}
  role="progressbar"
  aria-label={label}
  aria-valuenow={isDeterminate ? clamped : undefined}
  aria-valuemin="0"
  aria-valuemax="100"
>
  <span class="cui-progress-seg a"></span>
  <span class="cui-progress-seg b"></span>
  <span class="cui-progress-fill" style:--p={clamped / 100} style:--bar-color={resolvedColor}></span>
</span>

<style>
  .cui-progress {
    display: block;
    position: relative;
    height: 6px;
    border-radius: var(--cui-radius-badge);
    background: var(--cui-surface-3);
    overflow: hidden;
  }
  .cui-progress-seg,
  .cui-progress-fill {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--cui-primary);
  }
  .cui-progress-seg {
    transition: opacity var(--cui-duration-slow) var(--cui-ease-out);
  }
  .cui-progress.is-det .cui-progress-seg {
    opacity: 0;
    animation-play-state: paused;
  }
  .cui-progress-fill {
    width: 100%;
    background: var(--bar-color);
    transform-origin: 0 50%;
    transform: scaleX(var(--p, 0));
    opacity: 0;
    transition:
      transform 0.45s var(--cui-ease-out),
      opacity var(--cui-duration-slow) var(--cui-ease-out),
      background-color var(--cui-duration-slow) var(--cui-ease-out);
  }
  .is-det .cui-progress-fill {
    opacity: 1;
  }
  @media (prefers-reduced-motion: no-preference) {
    .cui-progress-seg.a {
      animation: cui-prog-a 1.6s cubic-bezier(0.65, 0.05, 0.35, 1) infinite;
    }
    .cui-progress-seg.b {
      animation: cui-prog-b 1.6s cubic-bezier(0.25, 0.6, 0.4, 1) 0.55s infinite;
    }
    @keyframes cui-prog-a {
      0% {
        left: -35%;
        right: 100%;
      }
      60%,
      100% {
        left: 100%;
        right: -90%;
      }
    }
    @keyframes cui-prog-b {
      0% {
        left: -200%;
        right: 100%;
      }
      60%,
      100% {
        left: 107%;
        right: -8%;
      }
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cui-progress-fill,
    .cui-progress-seg {
      transition: none;
    }
    .cui-progress-seg.a {
      left: 15%;
      right: 45%;
    }
  }
</style>
