<script lang="ts">
  /**
   * Arr configuration (M7-14): root folders, profiles, tags, collections,
   * plus disk space / health / status.
   */
  import { onMount } from 'svelte';
  import admin from '$lib/stores/arr-admin.svelte';
  import RootFolderEditor from '$lib/components/arr/RootFolderEditor.svelte';
  import ProfileEditor from '$lib/components/arr/ProfileEditor.svelte';
  import DelayProfileEditor from '$lib/components/arr/DelayProfileEditor.svelte';
  import TagEditor from '$lib/components/arr/TagEditor.svelte';
  import CollectionEditor from '$lib/components/arr/CollectionEditor.svelte';

  type Tab = 'folders' | 'profiles' | 'tags' | 'collections' | 'system';

  let tab = $state<Tab>('folders');

  const TABS: ReadonlyArray<{ id: Tab; label: string }> = [
    { id: 'folders', label: 'Root Folders' },
    { id: 'profiles', label: 'Profiles' },
    { id: 'tags', label: 'Tags' },
    { id: 'collections', label: 'Collections' },
    { id: 'system', label: 'System' },
  ];

  onMount(() => {
    void admin.fetchRootFolders();
    void admin.fetchQualityProfiles();
    void admin.fetchDelayProfiles();
    void admin.fetchTags();
    void admin.fetchCollections();
    void admin.fetchDiskSpace();
    void admin.fetchHealth();
    void admin.fetchStatus();
  });

  function fmtBytes(bytes: number): string {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return `${(bytes / Math.pow(k, i)).toFixed(1)} ${units[i]}`;
  }
</script>

<div class="page">
  <h1>Library Settings</h1>

  <div class="tabs" role="tablist">
    {#each TABS as t (t.id)}
      <button class:active={tab === t.id} role="tab" aria-selected={tab === t.id} onclick={() => (tab = t.id)}>
        {t.label}
      </button>
    {/each}
  </div>

  <div class="content">
    {#if tab === 'folders'}
      <RootFolderEditor
        folders={admin.rootFolders}
        onAdd={(path) => admin.addRootFolder(path)}
        onRemove={(id) => admin.removeRootFolder(id)}
      />
    {:else if tab === 'profiles'}
      <div class="stack">
        <ProfileEditor
          profiles={admin.qualityProfiles}
          onSave={(p) => admin.saveQualityProfile(p)}
          onRemove={(id) => admin.removeQualityProfile(id)}
        />
        <DelayProfileEditor
          profiles={admin.delayProfiles}
          onSave={(p) => admin.saveDelayProfile(p)}
          onRemove={(id) => admin.removeDelayProfile(id)}
        />
      </div>
    {:else if tab === 'tags'}
      <TagEditor tags={admin.tags} onSave={(t) => admin.saveTag(t)} onRemove={(id) => admin.removeTag(id)} />
    {:else if tab === 'collections'}
      <CollectionEditor collections={admin.collections} onSave={(c) => admin.saveCollection(c)} />
    {:else if tab === 'system'}
      <div class="stack">
        <section class="panel">
          <h3>Disk Space</h3>
          {#if admin.diskSpace.length === 0}
            <p class="empty">No disk data.</p>
          {:else}
            <ul>
              {#each admin.diskSpace as d (d.path)}
                <li>
                  <strong>{d.path}</strong>
                  <span class="meta">{fmtBytes(d.free_space)} free of {fmtBytes(d.total_space)}</span>
                </li>
              {/each}
            </ul>
          {/if}
        </section>

        <section class="panel">
          <h3>Health</h3>
          {#if admin.health.length === 0}
            <p class="empty">No health issues.</p>
          {:else}
            <ul>
              {#each admin.health as h (h.source + h.message)}
                <li class={`health-${h.kind}`}>
                  <strong>{h.source}</strong>
                  <span class="meta">{h.message} ({h.kind})</span>
                </li>
              {/each}
            </ul>
          {/if}
        </section>

        <section class="panel">
          <h3>Status</h3>
          {#if admin.status.length === 0}
            <p class="empty">No status.</p>
          {:else}
            <ul>
              {#each admin.status as s (s.version + (s.os ?? ''))}
                <li>
                  <strong>v{s.version}</strong>
                  <span class="meta">
                    {s.branch ?? ''}{s.os ? ` · ${s.os}` : ''}{s.build_time ? ` · ${s.build_time}` : ''}
                  </span>
                </li>
              {/each}
            </ul>
          {/if}
        </section>
      </div>
    {/if}
  </div>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 1.5rem;
  }
  h1 {
    margin: 0;
    font-size: 1.4rem;
    color: var(--cui-text-primary);
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .tabs button.active {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }
  .content {
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass-heavy);
    padding: 1.25rem 1.5rem;
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }
  h3 {
    margin: 0;
    font-size: 1rem;
    color: var(--cui-text-primary);
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-light);
    color: var(--cui-text-primary);
  }
  .meta {
    color: var(--cui-text-secondary);
    font-size: 0.8rem;
  }
  .empty {
    color: var(--cui-text-secondary);
    font-style: italic;
  }
  .health-warning {
    border-color: var(--cui-warning, var(--cui-danger));
  }
  .health-error {
    border-color: var(--cui-danger);
  }
  button {
    min-height: var(--cui-touch-min);
    padding: 0.3rem 0.7rem;
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    cursor: pointer;
    font: inherit;
  }
</style>
