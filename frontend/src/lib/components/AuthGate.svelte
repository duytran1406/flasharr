<!-- Lucian UX/UI Prompt #062 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#062 -->
<script lang="ts">
  import { CircleCheck } from 'lucide-svelte';
  import { tick } from 'svelte';
  import { Button } from '@media-set/core-ui';
  import { authStore } from '$lib/stores/auth.svelte';
  import OneTimeSecret from './ui/OneTimeSecret.svelte';

  /**
   * AuthGate — full-screen admin sign-in form shown by the root layout while
   * the session is unauthenticated. When no administrator exists yet it
   * creates one instead (POST /api/setup), then shows the one-time API key
   * before entering the app. Enhanced with Lucian #062 blinking-eye toggle,
   * live Caps Lock indicator, and error head-shake feedback.
   */

  let username = $state('');
  let password = $state('');
  let showPassword = $state(false);
  let capsLockOn = $state(false);
  let shaking = $state(false);
  let submitting = $state(false);
  let error = $state('');

  const needsSetup = $derived(authStore.session && !authStore.session.configured);
  const justCreated = $derived(needsSetup && authStore.setupApiKey !== null);

  function updateCapsLock(event: KeyboardEvent) {
    capsLockOn = Boolean(event.getModifierState?.('CapsLock'));
  }

  async function triggerShake() {
    shaking = false;
    await tick();
    shaking = true;
  }

  async function submit() {
    error = '';
    submitting = true;
    try {
      await authStore.submit(needsSetup ? 'setup' : 'login', username, password);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Authentication failed';
      await triggerShake();
    } finally {
      submitting = false;
    }
  }

  function enter() {
    authStore.finishSetup();
  }
</script>

<svelte:head>
  <title>{needsSetup ? 'Create administrator' : 'Sign in'} - Flasharr</title>
</svelte:head>

<div class="ux gate" role="main">
  {#if justCreated}
    <div class="panel u062">
      <div class="brand-lockup">
        <img src="/images/flasharr_logo.png" width="28" height="28" alt="" aria-hidden="true" />
        <span class="brand-wordmark">FLASHARR</span>
        <span class="status-glyph" aria-hidden="true"><CircleCheck size="1em" /></span>
      </div>
      <h1>Administrator created</h1>
      <p class="copy">
        Signed in as <b>{authStore.user?.username}</b>. Add this API key to Sonarr and Radarr, then
        open Flasharr.
      </p>
      <OneTimeSecret value={authStore.setupApiKey ?? ''} />
      <Button variant="primary" onclick={enter}>Continue to Flasharr</Button>
    </div>
  {:else}
    <form
      class="panel u062"
      class:shake={shaking}
      onanimationend={(e) => {
        if (e.target === e.currentTarget) shaking = false;
      }}
      onsubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <div class="brand-lockup">
        <img src="/images/flasharr_logo.png" width="28" height="28" alt="" aria-hidden="true" />
        <span class="brand-wordmark">FLASHARR</span>
      </div>
      <h1>{needsSetup ? 'Create administrator' : 'Sign in'}</h1>
      <p class="copy">
        {needsSetup
          ? 'Create the Flasharr administrator account.'
          : 'Use your Flasharr administrator account.'}
      </p>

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
            aria-describedby={error ? 'auth-gate-error' : undefined}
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
      </div>

      {#if error}
        <p id="auth-gate-error" class="error" role="alert">{error}</p>
      {/if}

      <Button variant="primary" type="submit" loading={submitting}>
        {needsSetup ? 'Create administrator' : 'Sign in'}
      </Button>
    </form>
  {/if}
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
    border-top-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    border-radius: 0;
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    box-shadow: var(--cui-shadow-glass);
  }

  /* Lucian #062 error head-shake feedback */
  .panel.shake {
    animation: u062-no 0.5s cubic-bezier(0.36, 0.07, 0.19, 0.97);
  }

  @keyframes u062-no {
    15% {
      transform: translateX(-9px) rotate(-0.5deg);
    }
    30% {
      transform: translateX(8px) rotate(0.4deg);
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
    gap: 0.65rem;
    padding-bottom: 0.75rem;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .brand-lockup img {
    width: 28px;
    height: 28px;
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 40%, transparent));
  }

  .brand-wordmark {
    font-family: var(--cui-font-heading);
    font-size: 0.9rem;
    font-weight: 800;
    letter-spacing: 0.16em;
    background: linear-gradient(135deg, var(--cui-text-primary) 0%, var(--cui-primary) 100%);
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
  }

  .status-glyph {
    margin-left: auto;
    font-size: 1.25rem;
    color: var(--cui-secondary);
  }

  .panel h1 {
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
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .u062-caps {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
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
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard),
      background-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u062-box:focus-within {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
    background: var(--cui-surface-1);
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
    outline: none;
  }

  .u062-box input:focus-visible {
    outline: none;
  }

  /* Lucian #062 blinking-eye password toggle */
  .u062-eye {
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    flex: none;
    border: 0;
    padding: 0;
    border-radius: var(--cui-radius-control, 8px);
    display: grid;
    place-items: center;
    background: transparent;
    color: var(--cui-text-tertiary);
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u062-eye:hover {
    color: var(--cui-text-primary);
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
    transition: transform 0.35s var(--cui-ease-spring);
  }

  .u062-eye[aria-pressed='false'] .u062-lid {
    transform: scaleY(0.5);
  }

  .u062-slash {
    stroke-dasharray: 24;
    stroke-dashoffset: 0;
    transition: stroke-dashoffset 0.35s var(--cui-ease-emphasized);
  }

  .u062-eye[aria-pressed='true'] .u062-slash {
    stroke-dashoffset: 24;
  }

  .error {
    margin: 0;
    padding: 0.65rem 0.85rem;
    background: color-mix(in srgb, var(--cui-danger) 8%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 35%, var(--cui-glass-border));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
  }
</style>
