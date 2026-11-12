<script lang="ts">
  /** Settings → Accounts: sign out, change the password, the Sonarr/Radarr API key. */
  import { onMount } from 'svelte';
  import { Button } from '@media-set/core-ui';
  import { fieldErrorsOf, messageOf, type FieldErrors } from '$lib/api/fieldErrors';
  import { authStore } from '$lib/stores/auth.svelte';
  import OneTimeSecret from '$lib/components/ui/OneTimeSecret.svelte';
  import SettingsCard from '../SettingsCard.svelte';

  let current = $state('');
  let next = $state('');
  let confirm = $state('');
  let changing = $state(false);
  let changed = $state(false);
  let passwordError = $state('');
  let fields = $state<FieldErrors>({});

  let keyIsSet = $state<boolean | null>(null);
  let newKey = $state<string | null>(null);
  let rotating = $state(false);
  let keyError = $state('');

  onMount(() => {
    authStore
      .apiKeyIsSet()
      .then((isSet) => (keyIsSet = isSet))
      .catch((err) => (keyError = messageOf(err, 'The key status could not be loaded.')));
  });

  async function changePassword(event: SubmitEvent) {
    event.preventDefault();
    passwordError = '';
    fields = {};
    changed = false;
    if (next !== confirm) {
      fields = { confirm: 'The two passwords differ.' };
      return;
    }
    changing = true;
    try {
      await authStore.changePassword(current, next);
      current = next = confirm = '';
      changed = true;
    } catch (err) {
      const problems = fieldErrorsOf(err);
      if (problems) fields = problems;
      else passwordError = messageOf(err, 'The password could not be changed.');
    } finally {
      changing = false;
    }
  }

  async function rotate() {
    if (keyIsSet && !confirmRotate()) return;
    rotating = true;
    keyError = '';
    try {
      newKey = await authStore.rotateApiKey();
      keyIsSet = true;
    } catch (err) {
      keyError = messageOf(err, 'The key could not be rotated.');
    } finally {
      rotating = false;
    }
  }

  function confirmRotate(): boolean {
    return window.confirm(
      'Sonarr and Radarr stop working with Flasharr until you give them the new key. Continue?',
    );
  }
</script>

<SettingsCard
  title="Signed in"
  description={`You are signed in as ${authStore.user?.username ?? '…'}.`}
>
  <div class="form-actions">
    <Button variant="secondary" icon="logout" onclick={() => authStore.logout()}>Sign out</Button>
  </div>
</SettingsCard>

<SettingsCard
  title="Change password"
  description="Other browsers signed in to this account are signed out; this one stays signed in."
>
  <form class="form-grid" onsubmit={changePassword}>
    <label class="form-field">
      <span>Current password</span>
      <input type="password" bind:value={current} autocomplete="current-password" required />
    </label>
    <label class="form-field">
      <span>New password (at least 12 characters)</span>
      <input
        type="password"
        bind:value={next}
        autocomplete="new-password"
        minlength="12"
        required
      />
      {#if fields.new_password}<span class="field-error">{fields.new_password}</span>{/if}
    </label>
    <label class="form-field">
      <span>Repeat the new password</span>
      <input type="password" bind:value={confirm} autocomplete="new-password" required />
      {#if fields.confirm}<span class="field-error">{fields.confirm}</span>{/if}
    </label>
    {#if passwordError}<p class="form-error" role="alert">{passwordError}</p>{/if}
    <div class="form-actions">
      <Button variant="primary" type="submit" loading={changing}>Change password</Button>
      {#if changed}<p class="form-ok" role="status">Password changed.</p>{/if}
    </div>
  </form>
</SettingsCard>

<SettingsCard
  title="API key for Sonarr and Radarr"
  description="Sonarr and Radarr use this key to reach Flasharr. It is shown only when it is created."
>
  {#if newKey}
    <OneTimeSecret value={newKey} />
  {:else if keyIsSet !== null}
    <p class="form-ok">{keyIsSet ? 'A key is set.' : 'No key is set.'}</p>
  {/if}
  {#if keyError}<p class="form-error" role="alert">{keyError}</p>{/if}
  <div class="form-actions">
    <Button
      variant={keyIsSet ? 'danger' : 'primary'}
      icon="autorenew"
      loading={rotating}
      onclick={rotate}
    >
      {keyIsSet ? 'Rotate key' : 'Create key'}
    </Button>
  </div>
</SettingsCard>
