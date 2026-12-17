<script lang="ts">
  import { Button } from '@media-set/core-ui';
  import { animeFly } from '$lib/animations';

  interface Props {
    onNext?: () => void;
  }

  let { onNext }: Props = $props();
</script>

<div class="panel-content" in:animeFly={{ y: 20, duration: 400 }}>
  <div class="features-grid">
    <div class="feature-item">
      <div class="feature-icon"><span class="material-icons" aria-hidden="true">bolt</span></div>
      <h3>High-Speed Engine</h3>
      <p>16-segment HTTP transfers with FSRG crash recovery and native BitTorrent.</p>
    </div>
    <div class="feature-item">
      <div class="feature-icon"><span class="material-icons" aria-hidden="true">hub</span></div>
      <h3>Embedded Automation</h3>
      <p>Native Radarr-lite, Sonarr-lite, and Bazarr-lite profiles with Jellyfin notifications.</p>
    </div>
    <div class="feature-item">
      <div class="feature-icon">
        <span class="material-icons" aria-hidden="true">auto_awesome</span>
      </div>
      <h3>Media Stream Probing</h3>
      <p>Pure-Rust MKV/MP4 header verification and automated .vi / .en subtitle linking.</p>
    </div>
  </div>

  <div class="welcome-actions">
    <Button variant="primary" size="lg" onclick={onNext}>
      BEGIN SETUP
      <span class="material-icons" aria-hidden="true">arrow_forward</span>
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

  .features-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--cui-space-md);
    flex: 1;
    align-content: center;
  }

  .feature-item {
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: var(--cui-space-lg);
    text-align: left;
    transition:
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      background var(--cui-duration-base) var(--cui-ease-standard),
      transform var(--cui-duration-base) var(--cui-ease-emphasized);
  }

  .feature-item:hover {
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    transform: translateY(-2px);
  }

  .feature-icon {
    margin-bottom: var(--cui-space-sm);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-1));
    color: var(--cui-primary);
  }

  .feature-icon .material-icons {
    font-size: 1.5rem;
  }

  .feature-item h3 {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    margin: 0 0 var(--cui-space-xs);
    color: var(--cui-text-primary);
  }

  .feature-item p {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    line-height: 1.5;
    margin: 0;
  }

  .welcome-actions {
    display: flex;
    justify-content: flex-end;
    margin-top: auto;
  }

  @media (max-width: 768px) {
    .panel-content {
      padding: var(--cui-space-md);
    }
    .features-grid {
      grid-template-columns: 1fr;
    }
    .welcome-actions {
      justify-content: stretch;
    }
  }
</style>
