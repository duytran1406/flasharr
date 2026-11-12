<script lang="ts">
  /**
   * First run: create the account, then show the Sonarr/Radarr API key once.
   * Integrations are added afterwards in Settings → Integrations.
   */
  import { Button } from '@media-set/core-ui';
  import { fieldErrorsOf, messageOf, type FieldErrors } from '$lib/api/fieldErrors';
  import { authStore } from '$lib/stores/auth.svelte';
  import AuthPanel from '../auth/AuthPanel.svelte';
  import OneTimeSecret from '../ui/OneTimeSecret.svelte';

  let username = $state('admin');
  let password = $state('');
  let confirm = $state('');
  let submitting = $state(false);
  let error = $state('');
  let fields = $state<FieldErrors>({});

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    error = '';
    fields = {};
    if (password !== confirm) {
      fields = { confirm: 'The two passwords differ.' };
      return;
    }
    submitting = true;
    try {
      await authStore.setup(username, password);
    } catch (err) {
      const problems = fieldErrorsOf(err);
      if (problems) fields = problems;
      else error = messageOf(err, 'The account could not be created.');
    } finally {
      submitting = false;
    }
  }
</script>

{#if authStore.setupApiKey}
  <AuthPanel
    title="Account created"
    intro="Sonarr and Radarr use this key to reach Flasharr as an indexer and a download client."
  >
    <OneTimeSecret value={authStore.setupApiKey} />
    <Button variant="primary" onclick={() => authStore.finishSetup()}>Continue to Flasharr</Button>
  </AuthPanel>
{:else}
  <AuthPanel
    title="Create your account"
    intro="Flasharr has no account yet. Create the one you will sign in with. Integrations are added later in Settings."
  >
    <form class="auth-form" onsubmit={submit}>
      <label class="auth-field">
        <span>Username</span>
        <input name="username" bind:value={username} autocomplete="username" required />
        {#if fields.username}<span class="auth-error">{fields.username}</span>{/if}
      </label>
      <label class="auth-field">
        <span>Password (at least 12 characters)</span>
        <input
          name="password"
          type="password"
          bind:value={password}
          autocomplete="new-password"
          minlength="12"
          required
        />
        {#if fields.password}<span class="auth-error">{fields.password}</span>{/if}
      </label>
      <label class="auth-field">
        <span>Repeat the password</span>
        <input
          name="confirm"
          type="password"
          bind:value={confirm}
          autocomplete="new-password"
          required
        />
        {#if fields.confirm}<span class="auth-error">{fields.confirm}</span>{/if}
      </label>
      {#if error}
        <p class="auth-error" role="alert">{error}</p>
      {/if}
      <Button variant="primary" type="submit" loading={submitting}>Create account</Button>
    </form>
  </AuthPanel>
{/if}
