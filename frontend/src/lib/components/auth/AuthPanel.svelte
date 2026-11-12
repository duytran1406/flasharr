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
  <title>{title} – Flasharr</title>
</svelte:head>

<div class="gate" role="main">
  <div class="panel">
    <span class="material-icons logo" aria-hidden="true">downloading</span>
    <p class="eyebrow">Flasharr</p>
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
      radial-gradient(circle at top, rgba(0, 243, 255, 0.14), transparent 45%),
      var(--cui-surface-0, #071018);
  }

  .panel {
    width: min(100%, 420px);
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    padding: 2rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass-heavy);
    box-shadow: var(--cui-shadow-glass);
  }

  .logo {
    font-size: 2rem;
    color: var(--cui-primary);
  }

  .eyebrow {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: 0.7rem;
    letter-spacing: 0.16em;
    text-transform: uppercase;
  }

  h1 {
    margin: 0;
    font-size: 1.35rem;
    color: var(--cui-text-primary);
  }

  .copy {
    margin: 0 0 0.5rem;
    color: var(--cui-text-secondary);
    font-size: 0.86rem;
    line-height: 1.5;
  }

  .panel :global(.auth-form) {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .panel :global(.auth-field) {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    color: var(--cui-text-secondary);
    font-size: 0.72rem;
    letter-spacing: 0.07em;
    text-transform: uppercase;
  }

  .panel :global(.auth-field input) {
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.6rem 0.75rem;
    font: inherit;
    text-transform: none;
    letter-spacing: normal;
  }

  .panel :global(.auth-error) {
    margin: 0;
    color: var(--cui-danger);
    font-size: 0.8rem;
    text-transform: none;
    letter-spacing: normal;
  }
</style>
