<script lang="ts">
  import { Button } from '@media-set/core-ui';
  import { animeFly } from '$lib/animations';
  import { setupStore } from '$lib/stores/setup.svelte';

  interface Props {
    isLoading: boolean;
    onBack?: () => void;
    onComplete?: () => void;
  }

  let { isLoading, onBack, onComplete }: Props = $props();
</script>

<div class="panel-content" in:animeFly={{ y: 20, duration: 400 }}>
  <div class="section-header">
    <div class="section-icon"><span class="material-icons" aria-hidden="true">task_alt</span></div>
    <div>
      <h2>Configuration Review</h2>
      <p>Verify your account and storage paths before completing setup.</p>
    </div>
  </div>

  <div class="review-grid">
    <div class="review-section">
      <div class="review-label">FSHARE ACCOUNT</div>
      <div class="review-item">
        <span class="material-icons" aria-hidden="true">email</span>
        <span class="mono">{setupStore.data.fshareEmail || 'Skipped'}</span>
      </div>
    </div>

    <div class="review-section">
      <div class="review-label">DOWNLOAD CONFIG</div>
      <div class="review-item">
        <span class="material-icons" aria-hidden="true">folder</span>
        <span class="mono">{setupStore.data.downloadPath}</span>
      </div>
      <div class="review-item">
        <span class="material-icons" aria-hidden="true">speed</span>
        <span class="mono">{setupStore.data.maxConcurrent} concurrent downloads</span>
      </div>
    </div>

    {#if setupStore.data.sonarrEnabled || setupStore.data.radarrEnabled || setupStore.data.jellyfinEnabled}
      <div class="review-section">
        <div class="review-label">INTEGRATIONS</div>
        {#if setupStore.data.sonarrEnabled}
          <div class="review-item">
            <span
              class="material-icons"
              class:validated={setupStore.sonarrValidated}
              class:not-validated={!setupStore.sonarrValidated}
              aria-hidden="true"
            >
              {setupStore.sonarrValidated ? 'check_circle' : 'cancel'}
            </span>
            <span class="mono">Sonarr: {setupStore.data.sonarrUrl}</span>
          </div>
        {/if}
        {#if setupStore.data.radarrEnabled}
          <div class="review-item">
            <span
              class="material-icons"
              class:validated={setupStore.radarrValidated}
              class:not-validated={!setupStore.radarrValidated}
              aria-hidden="true"
            >
              {setupStore.radarrValidated ? 'check_circle' : 'cancel'}
            </span>
            <span class="mono">Radarr: {setupStore.data.radarrUrl}</span>
          </div>
        {/if}
      </div>
    {/if}
  </div>

  <div class="action-bar">
    <Button variant="ghost" icon="arrow_back" onclick={onBack} disabled={isLoading}>BACK</Button>
    <Button
      variant="primary"
      icon="rocket_launch"
      loading={isLoading}
      disabled={isLoading}
      onclick={onComplete}
    >
      COMPLETE SETUP
    </Button>
  </div>
</div>

<style>
  .panel-content {
    padding: var(--cui-space-xl);
    min-height: 100%;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
  }

  .section-header {
    display: flex;
    align-items: center;
    gap: var(--cui-space-md);
    padding-bottom: var(--cui-space-md);
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .section-icon {
    width: 52px;
    height: 52px;
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    display: grid;
    place-items: center;
    flex-shrink: 0;
    color: var(--cui-primary);
  }

  .section-icon .material-icons {
    font-size: 1.65rem;
  }

  .section-header h2 {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
    font-weight: 700;
    margin: 0 0 var(--cui-space-xxs);
    color: var(--cui-text-primary);
  }

  .section-header p {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    margin: 0;
  }

  .review-grid {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    flex: 1;
  }

  .review-section {
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: var(--cui-space-md);
  }

  .review-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    color: var(--cui-primary);
    letter-spacing: 0.1em;
    margin-bottom: var(--cui-space-xs);
  }

  .review-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: 0.5rem 0;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .review-item:last-child {
    border-bottom: none;
  }

  .review-item .material-icons {
    font-size: 1.15rem;
    color: var(--cui-primary);
  }

  .review-item .material-icons.validated {
    color: var(--cui-secondary);
  }

  .review-item .material-icons.not-validated {
    color: var(--cui-danger);
  }

  .mono {
    color: var(--cui-text-primary);
    font: var(--cui-text-sm) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .action-bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    justify-content: flex-end;
    padding-top: var(--cui-space-md);
    border-top: 1px solid var(--cui-glass-border);
    margin-top: auto;
  }

  @media (max-width: 768px) {
    .panel-content {
      padding: var(--cui-space-md);
    }
    .action-bar {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
