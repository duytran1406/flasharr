<script lang="ts">
  /** Settings → General: the `general` section (instance name, public URL). */
  import { onMount } from 'svelte';
  import { Button } from '@media-set/core-ui';
  import { messageOf, type FieldErrors } from '$lib/api/fieldErrors';
  import { settingsStore } from '$lib/stores/settings.svelte';
  import SettingsCard from '../SettingsCard.svelte';

  let instanceName = $state('');
  let publicUrl = $state('');
  let dirty = $state(false);
  let saving = $state(false);
  let saved = $state(false);
  let error = $state('');
  let fields = $state<FieldErrors>({});

  // Take server values when they load or change elsewhere, unless the user is editing.
  $effect(() => {
    const general = settingsStore.general;
    if (!general || dirty) return;
    instanceName = general.instance_name;
    publicUrl = general.public_url ?? '';
  });

  onMount(() => {
    settingsStore
      .loadGeneral()
      .catch((err) => (error = messageOf(err, 'Settings could not be loaded.')));
  });

  function edited() {
    dirty = true;
    saved = false;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    error = '';
    fields = {};
    try {
      const problems = await settingsStore.saveGeneral({
        instance_name: instanceName.trim(),
        public_url: publicUrl.trim() === '' ? null : publicUrl.trim(),
      });
      if (problems) {
        fields = problems;
      } else {
        dirty = false;
        saved = true;
      }
    } catch (err) {
      error = messageOf(err, 'Settings could not be saved.');
    } finally {
      saving = false;
    }
  }
</script>

<SettingsCard
  title="General"
  description="How this Flasharr names itself and where it can be reached."
>
  <form class="form-grid" onsubmit={save}>
    <label class="form-field">
      <span>Instance name</span>
      <input bind:value={instanceName} oninput={edited} maxlength="64" required />
      {#if fields.instance_name}<span class="field-error">{fields.instance_name}</span>{/if}
    </label>
    <label class="form-field">
      <span>Public URL</span>
      <input
        bind:value={publicUrl}
        oninput={edited}
        type="url"
        placeholder="http://flasharr.local:8484"
      />
      <span class="field-help"
        >The address Sonarr and Radarr use to reach Flasharr. Leave empty to use the address of each
        request.</span
      >
      {#if fields.public_url}<span class="field-error">{fields.public_url}</span>{/if}
    </label>
    {#if error}<p class="form-error" role="alert">{error}</p>{/if}
    <div class="form-actions">
      <Button variant="primary" type="submit" loading={saving} disabled={!dirty}>Save</Button>
      {#if saved}<p class="form-ok" role="status">Saved.</p>{/if}
    </div>
  </form>
</SettingsCard>
