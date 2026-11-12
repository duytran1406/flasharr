<script lang="ts">
  /**
   * Shown in place of a page whose feature this build does not offer yet
   * (`GET /api/capabilities`). The page's own code never runs, so it makes no
   * request to an endpoint the server does not have.
   */
  import { Button } from '@media-set/core-ui';

  interface Props {
    /** What the page is, for example "Downloads". */
    label: string;
    /** Show a link to the settings page (hide it on the settings page itself). */
    showSettingsLink?: boolean;
  }

  let { label, showSettingsLink = true }: Props = $props();
</script>

<section class="not-in-build" aria-labelledby="not-in-build-title">
  <span class="material-icons icon" aria-hidden="true">construction</span>
  <h2 id="not-in-build-title">{label} is not in this build yet</h2>
  <p>
    Flasharr is being rebuilt one part at a time. This part arrives with a later milestone; until
    then this page stays empty on purpose instead of calling the old server.
  </p>
  {#if showSettingsLink}
    <Button variant="secondary" icon="settings_suggest" href="/settings">Open settings</Button>
  {/if}
</section>

<style>
  .not-in-build {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.75rem;
    max-width: 34rem;
    margin: 4rem auto;
    padding: 2rem;
    text-align: center;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass-heavy);
  }

  .icon {
    font-size: 2.5rem;
    color: var(--cui-primary);
  }

  h2 {
    margin: 0;
    font-size: 1.2rem;
    color: var(--cui-text-primary);
  }

  p {
    margin: 0 0 0.5rem;
    color: var(--cui-text-secondary);
    font-size: 0.9rem;
    line-height: 1.5;
  }
</style>
