<script lang="ts">
  import { onMount } from 'svelte';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import {
    deleteStreamSource,
    listStreamSources,
    parseSourceHeaders,
    publicSourceUrl,
    saveStreamSource,
    testStreamSource,
    type StreamSourcePlugin,
  } from '$lib/api/streamSources';

  let {
    plugin = 'web_stream',
    embeddedInBanner = false,
  }: { plugin?: StreamSourcePlugin; embeddedInBanner?: boolean } = $props();
  const uid = $props.id();
  const title = $derived(plugin === 'nuvio' ? 'Nuvio plugins' : 'Web stream sources');
  let instances = $state<PluginInstanceDto[]>([]);
  let busy = $state(true);
  let message = $state('');
  let error = $state('');
  let editing = $state<PluginInstanceDto | null>(null);
  let open = $state(false);
  let name = $state('');
  let enabled = $state(false);
  let preset = $state('generic');
  let baseUrl = $state('');
  let mirrors = $state('');
  let timeout = $state(10000);
  let manifest = $state('');
  let headers = $state('');
  let aesKey = $state('');
  let clearHeaders = $state(false);
  let clearKey = $state(false);
  let pendingDelete = $state<string | null>(null);

  const text = (value: unknown) => (typeof value === 'string' ? value : '');
  const secretSet = (key: string) =>
    editing?.secrets.some((secret) => secret.name === key && secret.set) ?? false;

  async function load() {
    busy = true;
    error = '';
    try {
      instances = await listStreamSources(plugin);
    } catch {
      error = 'Unable to load sources. Retry or check your session.';
    } finally {
      busy = false;
    }
  }
  onMount(() => {
    void load();
  });

  function edit(instance: PluginInstanceDto | null) {
    editing = instance;
    const settings = instance?.settings ?? {};
    name = instance?.name ?? '';
    enabled = instance?.enabled ?? false;
    preset = text(settings.preset) || 'generic';
    baseUrl = text(settings.base_url);
    const savedMirrors =
      typeof settings.mirror_urls === 'string'
        ? JSON.parse(settings.mirror_urls)
        : settings.mirror_urls;
    mirrors = Array.isArray(savedMirrors)
      ? savedMirrors.filter((v) => typeof v === 'string').join('\n')
      : '';
    timeout = typeof settings.timeout_ms === 'number' ? settings.timeout_ms : 10000;
    manifest = text(settings[plugin === 'nuvio' ? 'manifest_url' : 'remote_manifest_url']);
    headers = '';
    aesKey = '';
    clearHeaders = false;
    clearKey = false;
    error = '';
    message = '';
    open = true;
    pendingDelete = null;
  }

  function close() {
    open = false;
    editing = null;
    headers = '';
    aesKey = '';
    clearHeaders = false;
    clearKey = false;
  }

  function payload() {
    if (!name.trim()) throw new Error('Enter a source name.');
    const settings: Record<string, unknown> = { ...editing?.settings };
    const secrets: Record<string, string | null> = {};
    if (plugin === 'nuvio') settings.manifest_url = publicSourceUrl(manifest);
    else {
      if (!Number.isInteger(timeout) || timeout < 1000 || timeout > 30000) {
        throw new Error('Timeout must be between 1000 and 30000 milliseconds.');
      }
      Object.assign(settings, {
        preset,
        base_url: publicSourceUrl(baseUrl),
        timeout_ms: timeout,
        mirror_urls: JSON.stringify(
          mirrors
            .split('\n')
            .map((url) => url.trim())
            .filter(Boolean)
            .map(publicSourceUrl),
        ),
        remote_manifest_url: manifest.trim() ? publicSourceUrl(manifest) : null,
      });
      delete settings.headers;
      delete settings.aes_key;
      if (clearHeaders) secrets.headers = null;
      else if (headers.trim()) secrets.headers = parseSourceHeaders(headers);
      if (clearKey) secrets.aes_key = null;
      else if (aesKey.trim()) secrets.aes_key = aesKey.trim();
    }
    return { name: name.trim(), enabled, settings, secrets };
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    error = '';
    message = '';
    let input;
    try {
      input = payload();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Check the source settings.';
      return;
    }
    busy = true;
    try {
      const updated = await saveStreamSource(plugin, input, editing?.id);
      instances = [...instances.filter((item) => item.id !== updated.id), updated];
      close();
      message = 'Source saved.';
    } catch {
      error = 'Save failed. Check settings and your session, then retry.';
    } finally {
      busy = false;
    }
  }

  async function test(instance: PluginInstanceDto) {
    busy = true;
    error = '';
    message = '';
    try {
      const result = await testStreamSource(instance.id);
      message = result.healthy
        ? 'Connection test passed.'
        : 'Connection test failed. Check source configuration.';
    } catch {
      error = 'Connection test failed. Check source configuration or your session.';
    } finally {
      busy = false;
    }
  }

  async function remove(instance: PluginInstanceDto) {
    busy = true;
    error = '';
    message = '';
    try {
      await deleteStreamSource(instance.id);
      instances = instances.filter((item) => item.id !== instance.id);
      if (editing?.id === instance.id) close();
      pendingDelete = null;
      message = 'Source deleted.';
    } catch {
      error = 'Delete failed. Source retained; retry when connected.';
    } finally {
      busy = false;
    }
  }
</script>

<section aria-label={title} aria-busy={busy}>
  <header>
    {#if !embeddedInBanner}<h2>{title}</h2>{/if}
    <button type="button" disabled={busy} onclick={() => edit(null)}>Add source</button>
  </header>
  <p>
    {plugin === 'nuvio'
      ? 'Install only manifests and scripts you trust and are authorized to use.'
      : 'Configure authorized public JSON stream endpoints. Secrets stay write-only.'}
  </p>
  <p role="status">{busy ? 'Working…' : message}</p>
  {#if error}<p role="alert">{error}</p>{/if}
  <button type="button" disabled={busy} onclick={load}>Refresh sources</button>
  {#if !busy && !instances.length}<p>No sources configured.</p>{/if}
  <ul>
    {#each instances as instance (instance.id)}
      <li>
        <span><strong>{instance.name}</strong> · {instance.enabled ? 'Enabled' : 'Disabled'}</span>
        <div class="actions">
          <button type="button" disabled={busy} onclick={() => edit(instance)}
            >Edit <span class="sr-only">{instance.name}</span></button
          >
          <button type="button" disabled={busy} onclick={() => test(instance)}
            >Test <span class="sr-only">{instance.name}</span></button
          >
          {#if pendingDelete === instance.id}
            <span>Delete this source?</span>
            <button type="button" disabled={busy} onclick={() => remove(instance)}
              >Confirm delete</button
            >
            <button type="button" disabled={busy} onclick={() => (pendingDelete = null)}
              >Keep source</button
            >
          {:else}
            <button type="button" disabled={busy} onclick={() => (pendingDelete = instance.id)}
              >Delete <span class="sr-only">{instance.name}</span></button
            >
          {/if}
        </div>
      </li>
    {/each}
  </ul>
  {#if open}
    <form method="POST" aria-label={editing ? 'Edit source' : 'New source'} onsubmit={save}>
      <fieldset disabled={busy}>
        <legend>{editing ? 'Edit source' : 'New source'}</legend>
        <label for={`${uid}-name`}>Name (required)</label><input
          id={`${uid}-name`}
          name="name"
          required
          maxlength="120"
          bind:value={name}
        />
        <label class="check"
          ><input name="enabled" type="checkbox" bind:checked={enabled} /> Enabled</label
        >
        {#if plugin === 'web_stream'}
          <label for={`${uid}-preset`}>Preset</label>
          <select id={`${uid}-preset`} name="preset" bind:value={preset}>
            <option value="generic">Custom</option><option value="vidrock">Vidrock</option><option
              value="ophim">OPhim</option
            ><option value="kkphim">KKPhim</option><option value="nguonc">NguonC</option>
          </select>
          <label for={`${uid}-base`}>Base URL (required)</label><input
            id={`${uid}-base`}
            name="base_url"
            type="url"
            required
            bind:value={baseUrl}
          />
          <label for={`${uid}-mirrors`}>Mirror URLs (one per line)</label><textarea
            id={`${uid}-mirrors`}
            name="mirror_urls"
            rows="3"
            bind:value={mirrors}></textarea>
          <label for={`${uid}-timeout`}>Timeout (milliseconds)</label><input
            id={`${uid}-timeout`}
            name="timeout_ms"
            type="number"
            min="1000"
            max="30000"
            step="1"
            required
            bind:value={timeout}
          />
        {/if}
        <label for={`${uid}-manifest`}
          >{plugin === 'nuvio'
            ? 'Manifest URL (required)'
            : 'Remote preset manifest URL (optional)'}</label
        >
        <input
          id={`${uid}-manifest`}
          name="manifest_url"
          type="url"
          required={plugin === 'nuvio'}
          bind:value={manifest}
        />
        <p>
          No URL credentials, query parameters or fragments. Backend network safety checks still
          apply.
        </p>
        {#if plugin === 'web_stream'}
          <p id={`${uid}-secret-help`}>
            Leave secrets blank to retain stored values. Values are never returned. Clear explicitly
            removes a stored value.
          </p>
          <label for={`${uid}-headers`}
            >Headers JSON · {secretSet('headers') ? 'Stored' : 'Not stored'}</label
          >
          <input
            id={`${uid}-headers`}
            name="headers"
            type="password"
            autocomplete="new-password"
            spellcheck="false"
            aria-describedby={`${uid}-secret-help`}
            disabled={clearHeaders}
            bind:value={headers}
          />
          <label class="check"
            ><input name="clear_headers" type="checkbox" bind:checked={clearHeaders} /> Clear stored headers</label
          >
          <label for={`${uid}-key`}
            >AES key · {secretSet('aes_key') ? 'Stored' : 'Not stored'}</label
          >
          <input
            id={`${uid}-key`}
            name="aes_key"
            type="password"
            autocomplete="new-password"
            spellcheck="false"
            aria-describedby={`${uid}-secret-help`}
            disabled={clearKey}
            bind:value={aesKey}
          />
          <label class="check"
            ><input name="clear_key" type="checkbox" bind:checked={clearKey} /> Clear stored AES key</label
          >
        {/if}
        <div class="actions">
          <button type="submit">Save source</button><button type="button" onclick={close}
            >Cancel</button
          >
        </div>
      </fieldset>
    </form>
  {/if}
</section>

<style>
  section {
    color: var(--text-primary, #e4e9ef);
  }
  header,
  .actions {
    display: flex;
    gap: 0.75rem;
    align-items: center;
    flex-wrap: wrap;
  }
  header {
    justify-content: space-between;
  }
  h2 {
    font-size: 1.125rem;
  }
  p {
    color: var(--text-secondary, #a5afbd);
  }
  [role='alert'] {
    color: var(--color-danger, #fca5a5);
  }
  ul {
    list-style: none;
    padding: 0;
  }
  li {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    flex-wrap: wrap;
    padding-block: 1rem;
    border-bottom: 1px solid var(--border-color, #303a48);
  }
  fieldset {
    border: 0;
    padding: 1rem 0;
    max-width: 42rem;
    display: grid;
    gap: 0.65rem;
  }
  input,
  textarea,
  select,
  button {
    font: inherit;
    color: inherit;
    border: 1px solid var(--border-color, #485465);
    border-radius: 0.3rem;
    background: var(--bg-secondary, #151b25);
    padding: 0.65rem 0.8rem;
    min-height: 2.75rem;
  }
  input:not([type='checkbox']),
  textarea,
  select {
    width: 100%;
    box-sizing: border-box;
  }
  textarea {
    resize: vertical;
  }
  button {
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    border-color: var(--accent-primary, #5edbea);
  }
  :disabled {
    opacity: 0.6;
    cursor: default;
  }
  :focus-visible {
    outline: 2px solid var(--accent-primary, #5edbea);
    outline-offset: 3px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  input[type='checkbox'] {
    accent-color: var(--accent-primary, #5edbea);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
