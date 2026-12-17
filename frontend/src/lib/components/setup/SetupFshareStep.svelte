<script lang="ts">
  import { Button } from '@media-set/core-ui';
  import { animeFly } from '$lib/animations';
  import { setupStore } from '$lib/stores/setup.svelte';

  interface Props {
    isLoading: boolean;
    emailError: string;
    passwordError: string;
    validationError: string;
    onBack?: () => void;
    onNext?: () => void;
  }

  let { isLoading, emailError, passwordError, validationError, onBack, onNext }: Props = $props();
</script>

<div class="panel-content" in:animeFly={{ y: 20, duration: 400 }}>
  <div class="section-header">
    <div class="fshare-logo-box">
      <img src="/images/flasharr_logo.png" alt="Flasharr" />
    </div>
    <div>
      <h2>Fshare VIP Authentication</h2>
      <p>Connect your Fshare.vn account for direct VIP link resolution.</p>
    </div>
  </div>

  <div class="form-section">
    <div class="input-group">
      <label for="setup-fshare-email">EMAIL ADDRESS</label>
      <input
        type="email"
        id="setup-fshare-email"
        name="email"
        autocomplete="email"
        class="input-field"
        class:error={emailError}
        bind:value={setupStore.data.fshareEmail}
        placeholder="vip.member@example.com"
        disabled={isLoading}
        aria-invalid={!!emailError}
        aria-describedby={emailError ? 'setup-fshare-email-error' : undefined}
      />
      {#if emailError}
        <span id="setup-fshare-email-error" class="input-error" role="alert">{emailError}</span>
      {/if}
    </div>

    <div class="input-group">
      <label for="setup-fshare-password">PASSWORD</label>
      <input
        type="password"
        id="setup-fshare-password"
        name="password"
        autocomplete="current-password"
        class="input-field"
        class:error={passwordError}
        bind:value={setupStore.data.fsharePassword}
        placeholder="Enter your password"
        disabled={isLoading}
        aria-invalid={!!passwordError}
        aria-describedby={passwordError ? 'setup-fshare-password-error' : undefined}
      />
      {#if passwordError}
        <span id="setup-fshare-password-error" class="input-error" role="alert">
          {passwordError}
        </span>
      {/if}
    </div>

    {#if validationError}
      <div class="alert-box" role="alert" transition:animeFly={{ y: -10, duration: 300 }}>
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Authentication failed</strong>
          <p>{validationError}</p>
        </div>
      </div>
    {/if}

    <div class="info-box">
      <span class="material-icons" aria-hidden="true">info</span>
      <span>
        Need an Fshare account?
        <a href="https://fshare.vn/reg.php" target="_blank" rel="noopener noreferrer">
          Register at Fshare.vn
        </a>
      </span>
    </div>
  </div>

  <div class="action-bar">
    <Button variant="ghost" icon="arrow_back" onclick={onBack} disabled={isLoading}>BACK</Button>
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

  .fshare-logo-box {
    width: 52px;
    height: 52px;
    display: grid;
    place-items: center;
    flex-shrink: 0;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-1));
    padding: var(--cui-space-xs);
  }

  .fshare-logo-box img {
    width: 100%;
    height: 100%;
    object-fit: contain;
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

  .input-group {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .input-group label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
    letter-spacing: 0.08em;
  }

  .input-field {
    width: 100%;
    min-height: var(--cui-touch-min);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    padding: 0.65rem 0.85rem;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-family: var(--cui-font-body);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .input-field:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-primary);
  }

  .input-field.error {
    border-color: var(--cui-danger);
  }

  .input-field:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .input-error {
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }

  .alert-box {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
  }

  .alert-box .material-icons {
    color: var(--cui-danger);
    font-size: 1.25rem;
    flex-shrink: 0;
  }

  .alert-box strong {
    display: block;
    color: var(--cui-danger);
    font-size: var(--cui-text-sm);
    margin-bottom: var(--cui-space-xxs);
  }

  .alert-box p {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    margin: 0;
  }

  .info-box {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
  }

  .info-box .material-icons {
    color: var(--cui-primary);
    font-size: 1.15rem;
  }

  .info-box a {
    color: var(--cui-primary);
    text-decoration: none;
    font-weight: 600;
  }

  .info-box a:hover {
    text-decoration: underline;
    color: var(--cui-text-primary);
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
