<script lang="ts">
  /** The full-screen card used by the login form and the setup wizard. */
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    intro: string;
    children: Snippet;
  }

  let { title, intro, children }: Props = $props();
</script>

<svelte:head>
  <title>{title} - Flasharr</title>
</svelte:head>

<div class="gate" role="main">
  <div class="panel">
    <div class="brand-lockup">
      <span class="brand-emblem" aria-hidden="true">
        <span class="material-icons">bolt</span>
      </span>
      <div class="brand-copy">
        <span class="brand-wordmark">FLASHARR</span>
        <span class="brand-sub">MEDIA SUITE</span>
      </div>
    </div>
    <h1>{title}</h1>
    <p class="copy">{intro}</p>
    {@render children()}
  </div>
</div>

<style>
  .gate {
    min-height: 100vh;
    min-height: 100dvh;
    display: grid;
    place-items: center;
    padding: 1rem;
    background:
      radial-gradient(
        circle at 50% 0%,
        color-mix(in srgb, var(--cui-primary) 12%, transparent),
        transparent 45%
      ),
      radial-gradient(
        circle at 80% 85%,
        color-mix(in srgb, var(--cui-accent) 7%, transparent),
        transparent 50%
      ),
      var(--cui-surface-0);
  }

  .panel {
    position: relative;
    overflow: hidden;
    width: min(100%, 420px);
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 2.25rem 2rem;
    border: 1px solid var(--cui-glass-border);
    border-top-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    box-shadow: var(--cui-shadow-glass);
  }

  .panel::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .panel > * {
    position: relative;
    z-index: 1;
  }

  .brand-lockup {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding-bottom: 0.85rem;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .brand-emblem {
    width: 36px;
    height: 36px;
    border-radius: var(--cui-radius-control, 8px);
    display: grid;
    place-items: center;
    background: linear-gradient(
      145deg,
      color-mix(in srgb, var(--cui-primary) 22%, var(--cui-surface-2)),
      color-mix(in srgb, var(--cui-accent) 16%, var(--cui-surface-1))
    );
    border: 1px solid color-mix(in srgb, var(--cui-primary) 48%, var(--cui-glass-border));
    box-shadow: 0 0 16px color-mix(in srgb, var(--cui-primary) 28%, transparent);
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .brand-emblem .material-icons {
    font-size: 1.35rem;
    filter: drop-shadow(0 0 6px color-mix(in srgb, var(--cui-primary) 75%, transparent));
  }

  .brand-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .brand-wordmark {
    font-family: var(--cui-font-heading);
    font-size: 0.95rem;
    font-weight: 800;
    letter-spacing: 0.16em;
    line-height: 1.1;
    background: linear-gradient(135deg, var(--cui-text-primary) 0%, var(--cui-primary) 100%);
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
  }

  .brand-sub {
    font-family: var(--cui-font-mono);
    font-size: 0.58rem;
    font-weight: 700;
    letter-spacing: 0.22em;
    color: var(--cui-text-tertiary);
  }

  h1 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-2xl);
    font-weight: 800;
    letter-spacing: -0.02em;
    color: var(--cui-text-primary);
  }

  .copy {
    margin: -0.25rem 0 0.25rem;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }

  .panel :global(.auth-form) {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }

  .panel :global(.auth-field) {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .panel :global(.auth-field input) {
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.65rem 0.85rem;
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    text-transform: none;
    letter-spacing: normal;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .panel :global(.auth-field input:focus) {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
    outline: none;
  }

  .panel :global(.auth-error) {
    margin: 0;
    padding: 0.65rem 0.85rem;
    background: color-mix(in srgb, var(--cui-danger) 8%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 35%, var(--cui-glass-border));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    text-transform: none;
    letter-spacing: normal;
  }
</style>
