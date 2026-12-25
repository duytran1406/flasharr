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

<main class="ux gate">
  <div class="panel glass-panel">
    <div class="brand-lockup">
      <img src="/images/flasharr_logo.png" width="44" height="44" alt="" />
      <span>Flasharr</span>
    </div>
    <header>
      <h1>{title}</h1>
      <p>{intro}</p>
    </header>
    {@render children()}
  </div>
</main>

<style>
  .gate {
    position: relative;
    min-height: 100dvh;
    display: grid;
    grid-template-columns: minmax(0, 28rem);
    place-content: center;
    padding: var(--cui-space-md);
  }

  .panel {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--cui-space-lg);
    padding: clamp(var(--cui-space-lg), 5vw, var(--cui-space-xl));
  }

  .panel > * {
    position: relative;
    z-index: var(--cui-z-base);
  }

  .brand-lockup {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    font: 400 var(--cui-text-2xl)/1 var(--cui-font-display);
    color: var(--cui-primary);
  }

  h1 {
    font: 700 var(--cui-text-2xl)/1.2 var(--cui-font-heading);
    text-wrap: balance;
  }

  p {
    margin-top: var(--cui-space-xs);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
</style>
