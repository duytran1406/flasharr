<script lang="ts">
  /** The login form, shown by the root layout while there is no valid session. */
  import { Button } from '@media-set/core-ui';
  import { messageOf } from '$lib/api/fieldErrors';
  import { authStore } from '$lib/stores/auth.svelte';
  import AuthPanel from './auth/AuthPanel.svelte';

  let username = $state('');
  let password = $state('');
  let submitting = $state(false);
  let error = $state('');

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    error = '';
    submitting = true;
    try {
      await authStore.login(username, password);
      password = '';
    } catch (err) {
      error = messageOf(err, 'Login failed.');
    } finally {
      submitting = false;
    }
  }
</script>

<AuthPanel title="Sign in" intro="Use your Flasharr account.">
  <form class="auth-form" onsubmit={submit}>
    <label class="auth-field">
      <span>Username</span>
      <input name="username" bind:value={username} autocomplete="username" required />
    </label>
    <label class="auth-field">
      <span>Password</span>
      <input
        name="password"
        type="password"
        bind:value={password}
        autocomplete="current-password"
        required
      />
    </label>
    {#if error}
      <p class="auth-error" role="alert">{error}</p>
    {/if}
    <Button variant="primary" type="submit" loading={submitting}>Sign in</Button>
  </form>
</AuthPanel>
