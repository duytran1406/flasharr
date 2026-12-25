<!-- Lucian UX/UI Prompt #062 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#062 -->
<script lang="ts">
  import AuthPanel from './AuthPanel.svelte';
  import { Button } from '@media-set/core-ui';
  import { authStore } from '$lib/stores/auth.svelte';
  import OneTimeSecret from '../ui/OneTimeSecret.svelte';

  /**
   * AuthGate — full-screen admin sign-in form shown by the root layout while
   * the session is unauthenticated. When no administrator exists yet it
   * creates one instead (POST /api/setup), then shows the one-time API key
   * before entering the app. Enhanced with Lucian #062 blinking-eye toggle,
   * and live Caps Lock indicator.
   */

  let username = $state('');
  let password = $state('');
  let showPassword = $state(false);
  let capsLockOn = $state(false);
  let submitting = $state(false);
  let error = $state('');

  const needsSetup = $derived(authStore.session && !authStore.session.configured);
  const justCreated = $derived(needsSetup && authStore.setupApiKey !== null);

  function updateCapsLock(event: KeyboardEvent) {
    capsLockOn = Boolean(event.getModifierState?.('CapsLock'));
  }

  async function submit() {
    if (submitting) return;
    error = '';
    submitting = true;
    try {
      await authStore.submit(needsSetup ? 'setup' : 'login', username, password);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Authentication failed';
    } finally {
      submitting = false;
    }
  }

  function enter() {
    authStore.finishSetup();
  }
</script>

{#if justCreated}
  <AuthPanel
    title="Administrator created"
    intro={`Signed in as ${authStore.user?.username}. Add this API key to Sonarr and Radarr, then open Flasharr.`}
  >
    <OneTimeSecret value={authStore.setupApiKey ?? ''} />
    <Button variant="primary" onclick={enter}>Continue to Flasharr</Button>
  </AuthPanel>
{:else}
  <AuthPanel
    title={needsSetup ? 'Create administrator' : 'Sign in'}
    intro={needsSetup
      ? 'Create the Flasharr administrator account.'
      : 'Use your Flasharr administrator account.'}
  >
    <form
      class="u062"
      onsubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <div class="u062-f">
        <label for="auth-username">Username</label>
        <div class="u062-box">
          <input
            id="auth-username"
            name="username"
            bind:value={username}
            oninput={() => {
              if (error) error = '';
            }}
            autocomplete="username"
            minlength="3"
            maxlength="64"
            required
          />
        </div>
      </div>

      <div class="u062-f u062-pw" class:bad={Boolean(error)}>
        <div class="pw-label-row">
          <label for="auth-password">Password</label>
          <span class="u062-caps" class:on={capsLockOn} aria-live="polite">
            {capsLockOn ? 'Caps Lock is on' : ''}
          </span>
        </div>
        <div class="u062-box">
          <input
            id="auth-password"
            name="password"
            type={showPassword ? 'text' : 'password'}
            bind:value={password}
            onkeydown={updateCapsLock}
            onkeyup={updateCapsLock}
            onblur={() => (capsLockOn = false)}
            oninput={() => {
              if (error) error = '';
            }}
            aria-invalid={Boolean(error) || undefined}
            aria-describedby={error ? 'auth-gate-error' : needsSetup ? 'auth-format' : undefined}
            autocomplete={needsSetup ? 'new-password' : 'current-password'}
            minlength={needsSetup ? 12 : undefined}
            maxlength="256"
            required
          />
          <button
            class="u062-eye"
            type="button"
            aria-pressed={showPassword}
            aria-label={showPassword ? 'Hide password' : 'Show password'}
            onclick={() => (showPassword = !showPassword)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <g class="u062-lid">
                <path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z" />
                <circle cx="12" cy="12" r="3" />
              </g>
              <path class="u062-slash" d="M4 4l16 16" />
            </svg>
          </button>
        </div>
        {#if needsSetup}
          <span id="auth-format">Use at least 12 characters.</span>
        {/if}
      </div>

      {#if error}
        <p id="auth-gate-error" class="error" role="alert">{error}</p>
      {/if}

      <Button variant="primary" type="submit" loading={submitting}>
        {needsSetup ? 'Create administrator' : 'Sign in'}
      </Button>
    </form>
  </AuthPanel>
{/if}

<style>
  .u062 {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--cui-space-lg);
  }

  #auth-format {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .u062-f {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .pw-label-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  label {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }

  .u062-caps {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-warning);
    opacity: 0;
    transition: opacity var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u062-caps.on {
    opacity: 1;
  }

  .u062-box {
    position: relative;
    display: flex;
    align-items: center;
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-control);
    background: var(--cui-input-bg);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard),
      background-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u062-box:focus-within {
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 4px var(--ux-accent-soft);
    background: var(--cui-surface-2);
  }

  .u062-box input:focus-visible {
    outline: none;
  }

  @media (forced-colors: active) {
    .u062-box:focus-within {
      outline: 2px solid Highlight;
    }
  }

  @media (prefers-reduced-motion: no-preference) {
    .u062-f.bad .u062-box {
      animation: u062-no var(--cui-duration-glacial) cubic-bezier(0.36, 0.07, 0.19, 0.97);
    }
  }

  @keyframes u062-no {
    15% {
      transform: translateX(-9px);
    }
    30% {
      transform: translateX(8px);
    }
    45% {
      transform: translateX(-6px);
    }
    60% {
      transform: translateX(4px);
    }
    75% {
      transform: translateX(-2px);
    }
  }

  .u062-f.bad .u062-box {
    border-color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 6%, var(--cui-input-bg));
  }

  .u062-box input {
    flex: 1;
    min-width: 0;
    min-height: var(--cui-touch-min);
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    padding: 0.65rem 0.85rem;
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    text-transform: none;
    letter-spacing: normal;
  }

  /* Lucian #062 blinking-eye password toggle */
  .u062-eye {
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    flex: none;
    border: 0;
    padding: 0;
    border-radius: var(--cui-radius-control);
    display: grid;
    place-items: center;
    background: transparent;
    color: var(--cui-text-tertiary);
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .u062-eye:hover {
      color: var(--cui-primary);
    }
  }

  .u062-eye:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -3px;
  }

  .u062-eye svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.9;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u062-lid {
    transform-origin: 12px 12px;
    transition: transform var(--cui-duration-slow) var(--ux-spring);
  }

  .u062-eye[aria-pressed='false'] .u062-lid {
    transform: scaleY(0.5);
  }

  .u062-slash {
    stroke-dasharray: 24;
    stroke-dashoffset: 0;
    transition: stroke-dashoffset var(--cui-duration-slow) var(--ux-ease);
  }

  .u062-eye[aria-pressed='true'] .u062-slash {
    stroke-dashoffset: 24;
  }

  .error {
    margin: 0;
    padding: 0.65rem 0.85rem;
    background: color-mix(in srgb, var(--cui-danger) 8%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 35%, var(--cui-line));
    color: var(--cui-danger);
    font-size: var(--cui-text-sm);
    line-height: 1.45;
  }
</style>
