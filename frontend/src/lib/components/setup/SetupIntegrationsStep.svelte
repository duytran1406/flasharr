<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  import { Button } from '@media-set/core-ui';
  import { animeFly } from '$lib/animations';
  import { setupStore } from '$lib/stores/setup.svelte';

  interface Props {
    isLoading: boolean;
    onBack?: () => void;
    onSkip?: () => void;
    onNext?: () => void;
  }

  let { isLoading, onBack, onSkip, onNext }: Props = $props();
  let pressingSwitch = $state<'sonarr' | 'radarr' | null>(null);
</script>

<div class="panel-content" in:animeFly={{ y: 20, duration: 400 }}>
  <div class="section-header">
    <div class="section-icon"><span class="material-icons" aria-hidden="true">extension</span></div>
    <div>
      <h2>Optional Integrations</h2>
      <p>Connect external providers now, or configure plugins anytime in Settings.</p>
    </div>
  </div>

  <div class="form-section">
    <div class="integration-box">
      <div class="integration-header">
        <div class="integration-info">
          <img src="/images/integrations/sonarr.png" alt="Sonarr" class="integration-logo" />
          <span>Sonarr</span>
        </div>
        <label
          class="switch u433-row u433-sw-row"
          class:is-press={pressingSwitch === 'sonarr'}
          onpointerdown={(e) => {
            if (e.button === 0) pressingSwitch = 'sonarr';
          }}
          onpointerup={() => (pressingSwitch = null)}
          onpointerleave={() => (pressingSwitch = null)}
          onpointercancel={() => (pressingSwitch = null)}
        >
          <span class="sr-only">Enable Sonarr</span>
          <input
            class="u433-in"
            type="checkbox"
            role="switch"
            bind:checked={setupStore.data.sonarrEnabled}
            aria-label="Enable Sonarr"
            onkeydown={(e) => {
              if (e.key === ' ') pressingSwitch = 'sonarr';
            }}
            onkeyup={() => (pressingSwitch = null)}
          />
          <span class="slider u433-sw" aria-hidden="true"></span>
        </label>
      </div>
      {#if setupStore.data.sonarrEnabled}
        <div class="integration-fields" transition:animeFly={{ y: -10, duration: 300 }}>
          <label for="setup-sonarr-url">SONARR URL</label>
          <input
            id="setup-sonarr-url"
            name="sonarr-url"
            type="url"
            inputmode="url"
            autocomplete="url"
            spellcheck={false}
            class="input-field-sm"
            bind:value={setupStore.data.sonarrUrl}
            placeholder="http://localhost:8989"
          />
          <label for="setup-sonarr-api-key">SONARR API KEY</label>
          <input
            id="setup-sonarr-api-key"
            name="sonarr-api-key"
            type="password"
            autocomplete="off"
            spellcheck={false}
            class="input-field-sm"
            bind:value={setupStore.data.sonarrApiKey}
            placeholder="API Key"
          />
          <Button
            variant={setupStore.sonarrValidated ? 'success' : 'secondary'}
            size="sm"
            onclick={() => setupStore.testSonarr()}
            disabled={isLoading}
            title="Test Sonarr connection"
          >
            {setupStore.sonarrValidated ? 'CONNECTED' : 'TEST CONNECTION'}
          </Button>
        </div>
      {/if}
    </div>

    <div class="integration-box">
      <div class="integration-header">
        <div class="integration-info">
          <img src="/images/integrations/radarr.png" alt="Radarr" class="integration-logo" />
          <span>Radarr</span>
        </div>
        <label
          class="switch u433-row u433-sw-row"
          class:is-press={pressingSwitch === 'radarr'}
          onpointerdown={(e) => {
            if (e.button === 0) pressingSwitch = 'radarr';
          }}
          onpointerup={() => (pressingSwitch = null)}
          onpointerleave={() => (pressingSwitch = null)}
          onpointercancel={() => (pressingSwitch = null)}
        >
          <span class="sr-only">Enable Radarr</span>
          <input
            class="u433-in"
            type="checkbox"
            role="switch"
            bind:checked={setupStore.data.radarrEnabled}
            aria-label="Enable Radarr"
            onkeydown={(e) => {
              if (e.key === ' ') pressingSwitch = 'radarr';
            }}
            onkeyup={() => (pressingSwitch = null)}
          />
          <span class="slider u433-sw" aria-hidden="true"></span>
        </label>
      </div>
      {#if setupStore.data.radarrEnabled}
        <div class="integration-fields" transition:animeFly={{ y: -10, duration: 300 }}>
          <label for="setup-radarr-url">RADARR URL</label>
          <input
            id="setup-radarr-url"
            name="radarr-url"
            type="url"
            inputmode="url"
            autocomplete="url"
            spellcheck={false}
            class="input-field-sm"
            bind:value={setupStore.data.radarrUrl}
            placeholder="http://localhost:7878"
          />
          <label for="setup-radarr-api-key">RADARR API KEY</label>
          <input
            id="setup-radarr-api-key"
            name="radarr-api-key"
            type="password"
            autocomplete="off"
            spellcheck={false}
            class="input-field-sm"
            bind:value={setupStore.data.radarrApiKey}
            placeholder="API Key"
          />
          <Button
            variant={setupStore.radarrValidated ? 'success' : 'secondary'}
            size="sm"
            onclick={() => setupStore.testRadarr()}
            disabled={isLoading}
            title="Test Radarr connection"
          >
            {setupStore.radarrValidated ? 'CONNECTED' : 'TEST CONNECTION'}
          </Button>
        </div>
      {/if}
    </div>
  </div>

  <div class="action-bar">
    <Button variant="ghost" icon="arrow_back" onclick={onBack}>BACK</Button>
    <Button variant="secondary" onclick={onSkip}>SKIP</Button>
    <Button variant="primary" loading={isLoading} disabled={isLoading} onclick={onNext}>
      CONTINUE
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

  .form-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    flex: 1;
  }

  .integration-box {
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: var(--cui-space-md);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .integration-box:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
  }

  .integration-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }

  .integration-info {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .integration-logo {
    width: 36px;
    height: 36px;
    object-fit: contain;
  }

  .integration-info span {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .switch {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-height: var(--cui-touch-min);
    cursor: pointer;
    user-select: none;
  }

  .u433-in {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }

  .u433-sw {
    position: relative;
    display: inline-block;
    width: 52px;
    height: 30px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-glass-border);
    transition:
      background-color 0.3s var(--cui-ease-standard),
      border-color 0.3s var(--cui-ease-standard);
  }

  .u433-sw::after {
    position: absolute;
    content: '';
    height: 22px;
    width: 22px;
    left: 3px;
    top: 3px;
    background: var(--cui-text-secondary);
    border-radius: var(--cui-radius-full);
    transition:
      transform 0.55s cubic-bezier(0.3, 1.5, 0.5, 1),
      width 0.3s cubic-bezier(0.3, 1.5, 0.5, 1),
      background-color 0.25s var(--cui-ease-standard);
  }

  .u433-in:checked + .u433-sw {
    background: color-mix(in srgb, var(--cui-secondary) 18%, var(--cui-surface-0));
    border-color: var(--cui-secondary);
  }

  .u433-in:checked + .u433-sw::after {
    transform: translateX(22px);
    background: var(--cui-secondary);
  }

  .u433-row.is-press .u433-sw::after {
    width: 28px;
  }

  .u433-row.is-press .u433-in:checked + .u433-sw::after {
    transform: translateX(16px);
  }

  .u433-in:focus-visible + .u433-sw {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .u433-sw,
    .u433-sw::after {
      transition: none;
    }
  }

  .integration-fields {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-sm);
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-glass-border);
  }

  .integration-fields > label {
    color: var(--cui-text-secondary);
    font: 700 var(--cui-text-xs) var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .input-field-sm {
    width: 100%;
    min-height: var(--cui-touch-min);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    padding: 0.55rem 0.75rem;
    color: var(--cui-text-primary);
    font: var(--cui-text-sm) var(--cui-font-mono);
  }

  .input-field-sm:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-primary);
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

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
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
