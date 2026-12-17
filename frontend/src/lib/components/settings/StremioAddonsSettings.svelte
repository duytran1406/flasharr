<script lang="ts">
  import { Button, Modal, Tooltip } from '@media-set/core-ui';
  import { toasts } from '$lib/stores/toasts';
  import { get, post, put, del } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import type { CreatePluginInstance } from '$lib/api/generated/CreatePluginInstance';
  import type { UpdatePluginInstance } from '$lib/api/generated/UpdatePluginInstance';
  import type { TestPluginSettings } from '$lib/api/generated/TestPluginSettings';

  interface StremioAddon {
    id: string;
    name: string;
    // ponytail: v2 PluginInstanceDto carries no version/description/logo.
    // Manifest metadata is not fetched on preview/install in v2.
    // Add a manifest-fetch endpoint to populate these fields.
    version?: string | null;
    description?: string | null;
    logo?: string | null;
    enabled: boolean;
  }

  const STREMIO_PLUGIN = 'stremio';

  const PRESETS = [
    { name: 'Torrentio', url: 'https://torrentio.strem.fun/manifest.json' },
    { name: 'MediaFusion', url: 'https://mediafusion.elfhosted.com/manifest.json' },
    { name: 'Comet', url: 'https://comet.elfhosted.com/manifest.json' },
  ];

  let installUrl = $state('');
  let addons = $state<StremioAddon[]>([]);
  let instances = $state<PluginInstanceDto[]>([]);
  let preview = $state<StremioAddon | null>(null);
  let pendingDelete = $state<StremioAddon | null>(null);
  let message = $state('');
  let messageIsError = $state(false);
  let busy = $state(false);
  let refreshing = $state(false);
  let rowBusyId = $state<string | null>(null);
  let failedLogos = $state<string[]>([]);

  function setMessage(text: string, isError = false, toast = false) {
    message = text;
    messageIsError = isError;
    if (toast) {
      if (isError) toasts.error(text);
      else toasts.success(text);
    }
  }

  function isValidManifestUrl(value: string): boolean {
    try {
      const url = new URL(value.trim());
      return (
        url.protocol === 'https:' &&
        !url.username &&
        !url.password &&
        url.pathname.endsWith('/manifest.json')
      );
    } catch {
      return false;
    }
  }

  function originFromUrl(url: string): string {
    try {
      return new URL(url).origin;
    } catch {
      return url;
    }
  }

  function instanceToAddon(inst: PluginInstanceDto): StremioAddon {
    return {
      id: inst.id,
      name: inst.name,
      enabled: inst.enabled,
      // ponytail: v2 has no version/description/logo on PluginInstanceDto
      version: undefined,
      description: undefined,
      logo: undefined,
    };
  }

  function instanceFor(addon: StremioAddon): PluginInstanceDto | undefined {
    return instances.find((i) => i.id === addon.id);
  }

  async function loadAddons() {
    try {
      const all = await get<PluginInstanceDto[]>('/api/plugin-instances');
      const stremio = all.filter((i) => i.plugin === STREMIO_PLUGIN);
      instances = stremio;
      addons = stremio.map(instanceToAddon);
      failedLogos = [];
    } catch (error) {
      setMessage(error instanceof Error ? error.message : 'Unable to load addons.', true);
    }
  }

  async function previewAddon() {
    if (!isValidManifestUrl(installUrl)) {
      setMessage('Invalid manifest URL. Use a public HTTPS manifest endpoint.', true);
      return;
    }
    busy = true;
    setMessage('');
    try {
      const url = installUrl.trim();
      const name = originFromUrl(url);
      const body: TestPluginSettings = {
        settings: { manifest_id: name, name },
        secrets: { install_url: url },
      };
      await post('/api/plugins/stremio/test', body);
      // ponytail: v2 test_unsaved returns HealthCheckDto, not manifest metadata.
      // Preview shows URL origin as name; version/description/logo unavailable
      // until a manifest-fetch endpoint is added.
      preview = {
        id: '',
        name,
        version: undefined,
        description: undefined,
        logo: undefined,
        enabled: true,
      };
    } catch (error) {
      setMessage(error instanceof Error ? error.message : 'Unable to preview addon.', true, true);
    } finally {
      busy = false;
    }
  }

  async function installAddon() {
    busy = true;
    try {
      const url = installUrl.trim();
      const name = preview?.name || originFromUrl(url);
      const body: CreatePluginInstance = {
        plugin: STREMIO_PLUGIN,
        name,
        enabled: true,
        settings: { manifest_id: originFromUrl(url), name },
        secrets: { install_url: url },
      };
      await post<PluginInstanceDto>('/api/plugin-instances', body);
      installUrl = '';
      preview = null;
      setMessage('Addon added.', false, true);
      await loadAddons();
    } catch (error) {
      if (error instanceof ApiError && error.code === 'conflict') {
        const text = `${preview?.name ?? 'Addon'} already installed`;
        setMessage(text, true);
        toasts.warning(text);
        return;
      }
      setMessage(error instanceof Error ? error.message : 'Unable to add addon.', true, true);
    } finally {
      busy = false;
    }
  }

  async function refreshAll() {
    if (refreshing || addons.length === 0) return;
    refreshing = true;
    setMessage('');
    const queue = [...addons];
    const total = queue.length;
    let succeeded = 0;
    let failed = 0;
    const progressText = (done: number) =>
      `Refreshing ${done}/${total} addons. ${succeeded} success, ${failed} failed`;
    const toastId = toasts.info(progressText(0), null);
    try {
      for (const addon of queue) {
        try {
          await post(`/api/plugin-instances/${encodeURIComponent(addon.id)}/test`);
          succeeded += 1;
        } catch {
          failed += 1;
        }
        toasts.update(toastId, { message: progressText(succeeded + failed) });
      }
      toasts.update(toastId, {
        type: failed === 0 ? 'success' : 'warning',
        message: progressText(total),
        duration: 7000,
      });
      await loadAddons();
    } finally {
      refreshing = false;
    }
  }

  function pickPreset(name: string, url: string) {
    if (addons.some((addon) => addon.name.toLocaleLowerCase() === name.toLocaleLowerCase())) {
      toasts.warning(`${name} already installed`);
      return;
    }
    installUrl = url;
    preview = null;
    setMessage('');
  }

  async function toggleAddon(addon: StremioAddon) {
    rowBusyId = addon.id;
    try {
      const inst = instanceFor(addon);
      const body: UpdatePluginInstance = {
        name: inst?.name ?? addon.name,
        enabled: !addon.enabled,
        settings: inst?.settings ?? {},
        secrets: {},
      };
      await put<PluginInstanceDto>(`/api/plugin-instances/${encodeURIComponent(addon.id)}`, body);
      await loadAddons();
    } catch (error) {
      setMessage(error instanceof Error ? error.message : 'Unable to update addon status.', true);
    } finally {
      rowBusyId = null;
    }
  }

  async function moveAddon(addon: StremioAddon, offset: number) {
    const index = addons.indexOf(addon);
    const target = index + offset;
    if (target < 0 || target >= addons.length) return;
    // ponytail: v2 has no reorder endpoint for plugin instances.
    // Reorder is client-side only; server order is unchanged.
    // Add a PATCH /api/plugin-instances/reorder when server supports it.
    [addons[index], addons[target]] = [addons[target], addons[index]];
    addons = [...addons];
  }

  async function deleteAddon() {
    if (!pendingDelete) return;
    busy = true;
    try {
      await del(`/api/plugin-instances/${encodeURIComponent(pendingDelete.id)}`);
      pendingDelete = null;
      setMessage('Addon deleted.');
      await loadAddons();
    } catch (error) {
      setMessage(error instanceof Error ? error.message : 'Unable to delete addon.', true);
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    loadAddons();
  });
</script>

<section class="stremio-surface" aria-labelledby="stremio-addons-title">
  <div class="bento-head">
    <svg
      class="head-logo"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      ><path
        d="M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"
      ></path></svg
    >
    <h2 id="stremio-addons-title">STREMIO ADDONS</h2>
    <span class="installed-count">{addons.length} INSTALLED</span>
    <Tooltip text="Refresh addon manifests">
      <button
        class="refresh-action"
        type="button"
        aria-label="Refresh addon manifests"
        disabled={refreshing || busy || addons.length === 0}
        onclick={refreshAll}
        ><span class="material-icons" class:spinning={refreshing} aria-hidden="true">refresh</span
        ></button
      >
    </Tooltip>
  </div>
  <div class="card-banner">
    <div class="banner-dots"></div>
    <div class="banner-logo-ring" aria-hidden="true">
      <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        ><path
          d="M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 1 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"
        ></path></svg
      >
    </div>
  </div>
  <div class="bento-body">
    <div class="add-block">
      <form
        onsubmit={(event) => {
          event.preventDefault();
          previewAddon();
        }}
      >
        <input
          id="stremio-install-url"
          aria-label="Addon manifest URL"
          type="url"
          bind:value={installUrl}
          placeholder="https://addon.example.com/manifest.json"
          autocomplete="url"
          disabled={busy}
        />
        <Button
          class="primary-add"
          type="submit"
          size="sm"
          accent="var(--addon-accent)"
          title="Add addon"
          disabled={busy || !installUrl.trim()}>+</Button
        >
      </form>
      <div class="quick-add">
        <span>Quick add</span>
        {#each PRESETS as preset (preset.url)}
          <button type="button" disabled={busy} onclick={() => pickPreset(preset.name, preset.url)}
            ><svg
              class="puzzle-icon"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="1.5"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
              ><path
                d="M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"
              ></path></svg
            >
            {preset.name}</button
          >
        {/each}
      </div>
    </div>
    <div class="block-divider"></div>
    {#if message && messageIsError}
      <p class="status error" role="status" aria-live="polite">{message}</p>
    {/if}
    {#if addons.length}
      <div class="list-header">
        <h3>YOUR ADDONS</h3>
        <span>{addons.filter((addon) => addon.enabled).length} enabled</span>
      </div>
      <ol class="addon-list" aria-label="Addon resolution priority">
        {#each addons as addon, index (addon.id)}
          <li class="addon-card" class:disabled={!addon.enabled}>
            <div class="card-summary">
              <div class="addon-icon" aria-hidden="true">
                {#if addon.logo && !failedLogos.includes(addon.id)}
                  <img
                    src={addon.logo}
                    alt=""
                    referrerpolicy="no-referrer"
                    onerror={() => (failedLogos = [...failedLogos, addon.id])}
                  />
                {:else}
                  <svg
                    class="puzzle-icon"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.5"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    ><path
                      d="M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"
                    ></path></svg
                  >
                {/if}
              </div>
              <div class="addon-copy">
                <div class="addon-name">
                  <strong>{addon.name}</strong><span>· v{addon.version || 'latest'}</span>
                </div>
                <p>{addon.description || 'No description provided.'}</p>
              </div>
            </div>
            <div class="card-divider"></div>
            <div class="card-controls">
              <label class="addon-toggle">
                <input
                  type="checkbox"
                  checked={addon.enabled}
                  disabled={rowBusyId !== null}
                  onchange={() => toggleAddon(addon)}
                />
                <span aria-hidden="true"></span>
                <b>{addon.enabled ? 'Enabled' : 'Disabled'}</b>
              </label>
              <div class="row-actions">
                <Tooltip text="Move up in resolution priority">
                  <button
                    type="button"
                    class="icon-action"
                    aria-label={`Move ${addon.name} up`}
                    disabled={index === 0 || rowBusyId !== null}
                    onclick={() => moveAddon(addon, -1)}>↑</button
                  >
                </Tooltip>
                <Tooltip text="Move down in resolution priority">
                  <button
                    type="button"
                    class="icon-action"
                    aria-label={`Move ${addon.name} down`}
                    disabled={index === addons.length - 1 || rowBusyId !== null}
                    onclick={() => moveAddon(addon, 1)}>↓</button
                  >
                </Tooltip>
                <Tooltip text="Delete addon">
                  <button
                    type="button"
                    class="icon-action danger material-icons"
                    aria-label={`Delete ${addon.name}`}
                    disabled={rowBusyId !== null}
                    onclick={() => (pendingDelete = addon)}>delete</button
                  >
                </Tooltip>
              </div>
            </div>
          </li>
        {/each}
      </ol>
    {:else}
      <p class="empty-state">No addons installed. Add a manifest URL or choose a preset.</p>
    {/if}
  </div>
</section>

{#if preview}
  {@const addon = preview}
  <Modal
    open={true}
    onClose={() => !busy && (preview = null)}
    maxWidth="480px"
    ariaLabel={`Add ${addon.name}`}
  >
    {#snippet header()}
      <div class="modal-heading">
        <span class="modal-addon-icon" aria-hidden="true">
          {#if addon.logo && !failedLogos.includes(addon.id)}
            <img
              src={addon.logo}
              alt=""
              referrerpolicy="no-referrer"
              onerror={() => (failedLogos = [...failedLogos, addon.id])}
            />
          {:else}
            <svg
              class="puzzle-icon"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="1.5"
              stroke-linecap="round"
              stroke-linejoin="round"
              ><path
                d="M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"
              ></path></svg
            >
          {/if}
        </span>
        <strong>{addon.name} · v{addon.version || 'latest'}</strong>
      </div>
      <button
        class="close-action material-icons"
        type="button"
        aria-label="Close"
        disabled={busy}
        onclick={() => (preview = null)}>close</button
      >
    {/snippet}
    <p class="modal-copy">{addon.description || 'No description provided.'}</p>
    {#snippet footer()}
      <div class="modal-actions">
        <Button variant="ghost" size="md" disabled={busy} onclick={() => (preview = null)}
          >Cancel</Button
        ><Button
          variant="primary"
          size="md"
          accent="var(--addon-accent)"
          loading={busy}
          onclick={installAddon}>Import addon</Button
        >
      </div>
    {/snippet}
  </Modal>
{/if}

{#if pendingDelete}
  {@const addon = pendingDelete}
  <Modal
    open={true}
    onClose={() => !busy && (pendingDelete = null)}
    maxWidth="440px"
    accent="var(--cui-danger)"
    ariaLabel={`Delete ${addon.name}`}
  >
    {#snippet header()}
      <div class="modal-heading danger">
        <span class="material-icons" aria-hidden="true">delete</span><strong
          >Delete {addon.name}?</strong
        >
      </div>
      <button
        class="close-action material-icons"
        type="button"
        aria-label="Close"
        disabled={busy}
        onclick={() => (pendingDelete = null)}>close</button
      >
    {/snippet}
    <p class="modal-copy">
      This removes {addon.name} from the Stremio stream-resolution pipeline. Future searches and playback
      will no longer receive streams from this addon.
    </p>
    {#snippet footer()}
      <div class="modal-actions">
        <Button variant="ghost" size="md" disabled={busy} onclick={() => (pendingDelete = null)}
          >Cancel</Button
        ><Button variant="danger" size="md" loading={busy} onclick={deleteAddon}
          >Delete addon</Button
        >
      </div>
    {/snippet}
  </Modal>
{/if}

<style>
  .stremio-surface {
    --addon-accent: var(--cui-primary);
    display: flex;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    max-height: 100%;
    box-sizing: border-box;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 28%, var(--cui-glass-border));
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass);
    backdrop-filter: blur(12px);
    box-shadow: var(--cui-shadow-glass);
  }

  .bento-head,
  .card-banner,
  .refresh-action,
  .quick-add,
  .list-header,
  .card-summary,
  .card-controls,
  .addon-toggle,
  .row-actions,
  .modal-heading,
  .modal-actions {
    display: flex;
    align-items: center;
  }

  .bento-head {
    position: relative;
    flex: none;
    gap: 0.5rem;
    overflow: hidden;
    padding: 0.55rem 0.75rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--addon-accent) 12%, transparent),
      transparent 75%
    );
    font-family: var(--cui-font-mono);
  }

  .bento-head:after,
  .banner-dots {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--addon-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
  }

  .bento-head > * {
    position: relative;
    z-index: 1;
  }

  .bento-head h2 {
    flex: 1;
    margin: 0;
    color: var(--cui-text-primary);
    font-size: 0.75rem;
    font-weight: 800;
    letter-spacing: 0.12em;
  }

  .head-logo {
    width: 22px;
    height: 22px;
    color: var(--addon-accent);
    filter: drop-shadow(0 0 6px color-mix(in srgb, var(--addon-accent) 55%, transparent));
  }

  .installed-count {
    color: color-mix(in srgb, var(--addon-accent) 75%, var(--cui-text-secondary));
    font: 800 0.58rem/1 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .card-banner {
    position: relative;
    justify-content: center;
    height: 72px;
    box-sizing: border-box;
    flex: none;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--addon-accent) 14%, transparent),
      color-mix(in srgb, var(--addon-accent) 5%, var(--cui-surface-1)) 55%,
      var(--cui-surface-1)
    );
  }

  .banner-logo-ring {
    position: relative;
    z-index: 1;
    display: grid;
    width: 48px;
    height: 48px;
    place-items: center;
    flex: none;
  }

  .banner-logo-ring svg {
    width: 42px;
    height: 42px;
    color: var(--addon-accent);
    filter: drop-shadow(0 0 10px color-mix(in srgb, var(--addon-accent) 70%, transparent))
      drop-shadow(0 0 20px color-mix(in srgb, var(--addon-accent) 35%, transparent));
  }

  .bento-body {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow: hidden;
    padding: 0.75rem 0.85rem 0.25rem;
  }

  .refresh-action {
    display: grid;
    width: var(--cui-touch-min);
    min-width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    min-height: var(--cui-touch-min);
    place-items: center;
    flex: none;
    padding: 0;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 40%, var(--cui-glass-border));
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--addon-accent) 8%, var(--cui-surface-1));
    color: var(--addon-accent);
    cursor: pointer;
  }

  .refresh-action:hover:not(:disabled),
  .refresh-action:active:not(:disabled) {
    border-color: var(--addon-accent);
    background: color-mix(in srgb, var(--addon-accent) 16%, var(--cui-surface-1));
    color: var(--addon-accent);
  }

  .refresh-action:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .refresh-action .material-icons {
    font-size: 1rem;
  }

  .spinning {
    animation: spin 0.8s linear infinite;
  }

  .block-divider {
    height: 1px;
    background: var(--cui-glass-border);
  }

  .card-divider {
    height: 1px;
    background: color-mix(in srgb, var(--addon-accent) 20%, var(--cui-glass-border));
  }

  .block-divider {
    margin: 1rem 0;
  }

  .list-header h3 {
    color: var(--cui-text-secondary);
    font: 800 0.7rem/1 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .add-block form {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.5rem;
  }

  .add-block input {
    min-width: 0;
    min-height: var(--cui-touch-min);
    padding: 0.55rem 0.8rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font: 0.78rem var(--cui-font-mono);
  }

  .add-block input:focus-visible,
  .quick-add button:focus-visible,
  .refresh-action:focus-visible,
  .icon-action:focus-visible {
    outline: 2px solid var(--addon-accent);
    outline-offset: 2px;
  }

  :global(.primary-add.flasharr-btn) {
    display: grid;
    width: 44px;
    min-width: 44px;
    height: 44px;
    min-height: 44px;
    place-items: center;
    padding: 0;
    font-size: 1.15rem;
  }

  :global(.primary-add.flasharr-btn:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .quick-add {
    gap: 0.45rem;
    margin-top: 0.7rem;
    flex-wrap: wrap;
  }

  .quick-add > span {
    margin-right: 0.2rem;
    color: var(--cui-text-secondary);
    font-size: 0.72rem;
  }

  .quick-add button {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    min-height: var(--cui-touch-min);
    padding: 0.35rem 0.65rem;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 22%, var(--cui-glass-border));
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .quick-add button:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--addon-accent) 55%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--addon-accent) 10%, var(--cui-surface-1));
    color: var(--addon-accent);
  }

  .quick-add .puzzle-icon {
    width: 15px;
    height: 15px;
    color: var(--cui-text-tertiary);
  }

  .list-header {
    justify-content: space-between;
    gap: 1rem;
    flex: none;
  }

  .list-header h3 {
    margin: 0;
  }

  .list-header span {
    color: var(--cui-text-secondary);
    font-size: 0.72rem;
  }

  .status,
  .empty-state {
    margin: 0.75rem 0 0;
    color: var(--cui-success);
    font-size: 0.75rem;
    line-height: 1.45;
  }

  .status.error {
    color: var(--cui-danger);
  }

  .empty-state {
    padding: 1rem 0;
    color: var(--cui-text-secondary);
  }

  .addon-list {
    display: grid;
    width: 100%;
    min-width: 0;
    min-height: 0;
    align-content: start;
    gap: 0.65rem;
    padding: 0 0.35rem 0.25rem 0;
    margin: 0.8rem 0 0;
    overflow-x: hidden;
    overflow-y: auto;
    overscroll-behavior-y: contain;
    list-style: none;
    scrollbar-gutter: stable;
  }

  .addon-card {
    position: relative;
    width: auto;
    max-width: 100%;
    min-width: 0;
    box-sizing: border-box;
    padding: 0.8rem;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 24%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--addon-accent) 7%, var(--cui-surface-2)),
      var(--cui-surface-2) 55%,
      color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-2))
    );
    transition:
      opacity var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .addon-card:hover {
    border-color: color-mix(in srgb, var(--addon-accent) 45%, var(--cui-glass-border));
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--addon-accent) 10%, var(--cui-surface-2)),
      var(--cui-surface-2) 52%,
      color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-2))
    );
  }

  .addon-card.disabled {
    opacity: 0.62;
  }

  .card-summary {
    min-width: 0;
    align-items: flex-start;
    gap: 0.65rem;
  }

  .addon-icon {
    display: grid;
    width: 44px;
    height: 44px;
    place-items: center;
    flex: none;
    overflow: hidden;
    border-radius: 50%;
  }

  .puzzle-icon {
    width: 24px;
    height: 24px;
    flex: none;
  }

  .addon-icon img {
    width: 44px;
    height: 44px;
    border-radius: 50%;
    object-fit: cover;
  }

  .addon-copy {
    min-width: 0;
    flex: 1;
  }

  .addon-name {
    display: flex;
    align-items: baseline;
    gap: 0.35rem;
    min-width: 0;
  }

  .addon-name strong {
    overflow: hidden;
    color: var(--cui-text-primary);
    font-size: 0.86rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .addon-name span {
    color: var(--cui-text-tertiary);
    font: 600 0.7rem var(--cui-font-mono, monospace);
    white-space: nowrap;
  }

  .addon-copy p {
    display: -webkit-box;
    overflow: hidden;
    margin: 0.3rem 0 0;
    color: var(--cui-text-secondary);
    font-size: 0.75rem;
    line-height: 1.45;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
  }

  .card-divider {
    margin: 0.15rem 0;
  }

  .card-controls {
    justify-content: space-between;
    gap: 0.75rem;
  }

  .addon-toggle {
    gap: 0.55rem;
    min-height: 40px;
    cursor: pointer;
  }

  .addon-toggle input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .addon-toggle > span {
    position: relative;
    width: 34px;
    height: 20px;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 32%, var(--cui-glass-border));
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-0);
  }

  .addon-toggle > span:after {
    content: '';
    position: absolute;
    top: 3px;
    left: 3px;
    width: 12px;
    height: 12px;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    background: var(--cui-text-tertiary);
    transition:
      transform var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .addon-toggle input:checked + span {
    border-color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 14%, var(--cui-surface-0));
    box-shadow: 0 0 10px color-mix(in srgb, var(--cui-secondary) 18%, transparent);
  }

  .addon-toggle input:checked + span:after {
    transform: translate(14px);
    border-color: var(--cui-secondary);
    background: var(--cui-secondary);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-secondary) 70%, transparent);
  }

  .addon-toggle input:focus-visible + span {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .addon-toggle b {
    color: var(--cui-text-secondary);
    font: 800 0.68rem/1 var(--cui-font-mono);
    letter-spacing: 0.04em;
  }

  .addon-toggle input:checked ~ b {
    color: var(--cui-secondary);
  }

  .row-actions {
    gap: 0.25rem;
  }

  .icon-action {
    display: grid;
    place-items: center;
    width: 44px;
    min-width: 44px;
    height: 44px;
    min-height: 44px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 7px;
    background: transparent;
    color: var(--cui-text-secondary);
    font-size: 0.9rem;
    cursor: pointer;
  }

  .icon-action:hover:not(:disabled) {
    border-color: var(--cui-glass-border);
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .icon-action.danger {
    color: var(--cui-danger);
    font-size: 1rem;
  }

  .icon-action:disabled {
    opacity: 0.3;
    cursor: not-allowed;
  }

  .modal-heading {
    gap: 0.55rem;
    min-width: 0;
  }

  .modal-heading .material-icons {
    color: var(--addon-accent);
  }

  .modal-addon-icon {
    display: grid;
    width: 34px;
    height: 34px;
    place-items: center;
    flex: none;
    overflow: hidden;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 30%, var(--cui-glass-border));
    border-radius: 8px;
    background: color-mix(in srgb, var(--addon-accent) 8%, transparent);
  }

  .modal-addon-icon img {
    width: 24px;
    height: 24px;
    object-fit: contain;
  }

  .modal-heading.danger .material-icons,
  .modal-heading.danger strong {
    color: var(--cui-danger);
  }

  .close-action {
    display: grid;
    place-items: center;
    width: 44px;
    min-width: 44px;
    height: 44px;
    min-height: 44px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .modal-copy {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: 0.82rem;
    line-height: 1.55;
  }

  .modal-actions {
    justify-content: flex-end;
    gap: 0.5rem;
    width: 100%;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (max-width: 900px) {
    .stremio-surface {
      height: auto;
      max-height: none;
      overflow: visible;
    }
    .addon-list {
      height: auto;
      overflow: visible;
    }
  }

  @media (max-width: 600px) {
    .card-banner {
      min-height: 72px;
    }
    .refresh-action {
      width: 44px;
      height: 44px;
    }
    .bento-body {
      padding: 0.7rem 0.7rem 0.25rem;
    }
    .add-block form {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    :global(.primary-add.flasharr-btn) {
      width: 44px;
      height: 44px;
    }
    .quick-add button {
      min-height: 44px;
    }
    .card-summary {
      display: grid;
      grid-template-columns: 44px minmax(0, 1fr);
    }
    .card-controls {
      align-items: flex-end;
      flex-direction: column;
    }
    .addon-toggle {
      min-height: 44px;
      align-self: flex-start;
    }
    .row-actions {
      align-self: stretch;
      justify-content: flex-end;
    }
    .icon-action {
      width: 44px;
      height: 44px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinning {
      animation: none;
    }
    .addon-card,
    .addon-toggle > span:after {
      transition: none;
    }
  }
</style>
