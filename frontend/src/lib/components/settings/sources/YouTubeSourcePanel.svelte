<script lang="ts">
  import { onMount } from 'svelte';
  import {
    deleteYouTubeSource,
    listYouTubeSources,
    saveYouTubeSource,
    testYouTubeSource,
  } from '$lib/api/youtube';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';

  let { embeddedInBanner = false }: { embeddedInBanner?: boolean } = $props();
  let sources = $state<PluginInstanceDto[]>([]);
  let editing = $state<PluginInstanceDto | undefined>();
  let name = $state('YouTube');
  let enabled = $state(true);
  let apiKey = $state('');
  let busy = $state(false);
  let loading = $state(true);
  let error = $state('');
  let notice = $state('');
  let deleting = $state<string | null>(null);
  const uid = $props.id();
  const keySet = $derived(
    editing?.secrets.some((secret) => secret.name === 'api_key' && secret.set),
  );

  function reset() {
    editing = undefined;
    name = 'YouTube';
    enabled = true;
    apiKey = '';
  }

  function edit(source: PluginInstanceDto) {
    editing = source;
    name = source.name;
    enabled = source.enabled;
    apiKey = '';
    deleting = null;
    error = '';
    notice = '';
  }

  async function run(action: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = '';
    notice = '';
    try {
      await action();
    } catch {
      // Never display provider errors that could contain submitted credentials.
      error = 'Request failed. Check configuration, API quota and server availability, then retry.';
    } finally {
      busy = false;
    }
  }

  async function reload() {
    try {
      sources = await listYouTubeSources();
    } catch {
      error = 'Unable to load YouTube sources. Retry when the server is available.';
    } finally {
      loading = false;
    }
  }

  async function save() {
    await run(async () => {
      const saved = await saveYouTubeSource(name, enabled, apiKey, editing);
      sources = [...sources.filter((source) => source.id !== saved.id), saved];
      reset();
      notice = 'Source saved. API key stored through the encrypted secret store.';
    });
    apiKey = '';
  }

  async function remove(source: PluginInstanceDto) {
    await run(async () => {
      await deleteYouTubeSource(source.id);
      sources = sources.filter((item) => item.id !== source.id);
      if (editing?.id === source.id) reset();
      deleting = null;
      notice = 'Source removed.';
    });
  }

  async function test(source: PluginInstanceDto) {
    await run(async () => {
      const check = await testYouTubeSource(source.id);
      notice = check.healthy
        ? 'Connection healthy.'
        : 'Connection unavailable. Verify key and quota.';
    });
  }

  onMount(() => {
    void reload();
  });
</script>

<section aria-label="YouTube source configuration" aria-busy={busy || loading}>
  <header>
    {#if !embeddedInBanner}<h3 id={`${uid}-heading`}>YouTube</h3>{/if}
    <span class="stream-only">Stream only</span>
  </header>
  <p>
    Search with the official YouTube Data API. Playback uses the official player; downloads, stream
    extraction and cookie authentication are unavailable.
  </p>
  <p class="hint">
    API keys are write-only. Restrict your key to YouTube Data API v3 in Google Cloud. Search
    consumes API quota. Transcripts may be unavailable without authorized captions access.
  </p>

  {#if error}<p role="alert" class="error">{error}</p>{/if}
  <p role="status">{notice}</p>
  {#if loading}
    <p>Loading sources…</p>
  {:else}
    <div class="source-list">
      {#each sources as source (source.id)}
        <div class="source-row">
          <div>
            <strong>{source.name}</strong>
            <span class="hint"
              >{source.enabled ? 'Enabled' : 'Disabled'} · API key {source.secrets.some(
                (secret) => secret.name === 'api_key' && secret.set,
              )
                ? 'set'
                : 'not set'}</span
            >
          </div>
          <div class="actions">
            <button type="button" disabled={busy} onclick={() => edit(source)}>Edit</button>
            <button type="button" disabled={busy} onclick={() => void test(source)}>Test</button>
            <button type="button" disabled={busy} onclick={() => (deleting = source.id)}
              >Delete</button
            >
          </div>
          {#if deleting === source.id}
            <div class="confirm">
              <p>Delete {source.name} and its stored API key?</p>
              <button type="button" disabled={busy} onclick={() => void remove(source)}
                >Confirm delete</button
              >
              <button type="button" disabled={busy} onclick={() => (deleting = null)}>Cancel</button
              >
            </div>
          {/if}
        </div>
      {:else}<p>No YouTube source configured.</p>{/each}
    </div>
  {/if}
  <button type="button" disabled={busy || loading} onclick={() => void run(reload)}
    >Refresh sources</button
  >

  <form
    method="POST"
    aria-labelledby={`${uid}-form-heading`}
    onsubmit={(event) => {
      event.preventDefault();
      void save();
    }}
  >
    <h4 id={`${uid}-form-heading`}>{editing ? 'Edit source' : 'Add source'}</h4>
    <label for={`${uid}-name`}>Source name (required)</label>
    <input
      name="source_name"
      id={`${uid}-name`}
      bind:value={name}
      required
      maxlength="120"
      disabled={busy || loading}
    />
    <label for={`${uid}-key`}>{editing ? 'Replacement API key' : 'API key (required)'}</label>
    <input
      name="api_key"
      id={`${uid}-key`}
      type="password"
      bind:value={apiKey}
      autocomplete="new-password"
      spellcheck={false}
      required={!editing || !keySet}
      disabled={busy || loading}
      aria-describedby={`${uid}-key-help`}
    />
    <p id={`${uid}-key-help`} class="hint">
      {editing
        ? 'Leave blank to retain the stored key. Enter a replacement to rotate it. Delete the source to remove its key.'
        : 'Stored encrypted by the server. Never returned to this form.'}
    </p>
    <label class="toggle"
      ><input type="checkbox" name="enabled" bind:checked={enabled} disabled={busy || loading} /> Enabled</label
    >
    <div class="actions">
      <button type="submit" disabled={busy || loading}>{busy ? 'Working…' : 'Save source'}</button>
      {#if editing}<button type="button" disabled={busy} onclick={reset}>Cancel edit</button>{/if}
    </div>
  </form>
</section>

<style>
  section {
    color: var(--text-primary, #e2e8f0);
  }
  header,
  .actions {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    flex-wrap: wrap;
  }
  h3,
  h4,
  p {
    margin: 0.5rem 0;
  }
  h3 {
    font-size: 1.1rem;
  }
  .stream-only {
    color: var(--cui-primary, #67e8f9);
    font-size: 0.8rem;
  }
  .hint {
    color: var(--text-secondary, #a1a1aa);
    font-size: 0.85rem;
  }
  .error {
    color: #fda4af;
  }
  form,
  .source-row {
    border-top: 1px solid var(--border-color, #334155);
    margin-top: 1rem;
    padding-top: 1rem;
  }
  form {
    display: grid;
    gap: 0.5rem;
  }
  label {
    font-size: 0.9rem;
  }
  input:not([type='checkbox']) {
    width: 100%;
    box-sizing: border-box;
    padding: 0.65rem;
    color: inherit;
    background: var(--bg-secondary, #111827);
    border: 1px solid var(--border-color, #475569);
    border-radius: 0.3rem;
  }
  button {
    padding: 0.5rem 0.8rem;
    color: inherit;
    background: transparent;
    border: 1px solid var(--border-color, #475569);
    border-radius: 0.3rem;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  button:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--cui-primary, #67e8f9);
    outline-offset: 3px;
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .confirm {
    padding: 0.5rem 0;
  }
</style>
