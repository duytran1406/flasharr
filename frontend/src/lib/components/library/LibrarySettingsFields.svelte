<!--
  Library folder + quality profile pickers shared by the add, edit and bulk
  edit dialogs. `allowUnchanged` adds a "Keep current" choice (value null).
-->
<script lang="ts">
  import { resolve } from '$app/paths';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import { formatFreeSpace } from './libraryCrud';

  interface Props {
    rootFolderId: number | null;
    qualityProfileId: number | null;
    rootFolders: RootFolderDto[];
    profiles: QualityProfileDto[];
    loading?: boolean;
    allowUnchanged?: boolean;
    disabled?: boolean;
  }

  let {
    rootFolderId = $bindable(),
    qualityProfileId = $bindable(),
    rootFolders,
    profiles,
    loading = false,
    allowUnchanged = false,
    disabled = false,
  }: Props = $props();

  const uid = $props.id();
  const UNCHANGED = '';

  const rootValue = $derived(rootFolderId === null ? UNCHANGED : String(rootFolderId));
  const profileValue = $derived(qualityProfileId === null ? UNCHANGED : String(qualityProfileId));
  const selectedProfile = $derived(profiles.find((p) => Number(p.id) === qualityProfileId));

  function onRoot(e: Event) {
    const v = (e.currentTarget as HTMLSelectElement).value;
    rootFolderId = v === UNCHANGED ? null : Number(v);
  }

  function onProfile(e: Event) {
    const v = (e.currentTarget as HTMLSelectElement).value;
    qualityProfileId = v === UNCHANGED ? null : Number(v);
  }
</script>

<div class="lsf">
  <div class="lsf-field">
    <label class="lsf-label" for="{uid}-root">Library folder</label>
    <select
      id="{uid}-root"
      class="lsf-select"
      value={rootValue}
      onchange={onRoot}
      disabled={disabled || loading || (rootFolders.length === 0 && !allowUnchanged)}
      aria-describedby="{uid}-root-hint"
    >
      {#if allowUnchanged}
        <option value={UNCHANGED}>Keep current folder</option>
      {/if}
      {#if loading}
        <option value={UNCHANGED} disabled={!allowUnchanged}>Loading folders…</option>
      {/if}
      {#each rootFolders as root (root.id)}
        {@const free = formatFreeSpace(root.free_space)}
        <option value={String(root.id)}>{root.path}{free ? ` · ${free}` : ''}</option>
      {/each}
    </select>
    {#if !loading && rootFolders.length === 0}
      <p class="lsf-hint warn" id="{uid}-root-hint">
        No library folder is set up yet.
        <a href={resolve('/arr/settings')}>Add a library folder</a> first.
      </p>
    {:else}
      <p class="lsf-hint" id="{uid}-root-hint">
        Where finished files are stored for your media server.
      </p>
    {/if}
  </div>

  <div class="lsf-field">
    <label class="lsf-label" for="{uid}-profile">Quality profile</label>
    <select
      id="{uid}-profile"
      class="lsf-select"
      value={profileValue}
      onchange={onProfile}
      disabled={disabled || loading || (profiles.length === 0 && !allowUnchanged)}
      aria-describedby="{uid}-profile-hint"
    >
      {#if allowUnchanged}
        <option value={UNCHANGED}>Keep current profile</option>
      {/if}
      {#if loading}
        <option value={UNCHANGED} disabled={!allowUnchanged}>Loading profiles…</option>
      {/if}
      {#each profiles as profile (profile.id)}
        <option value={String(profile.id)}>{profile.name}</option>
      {/each}
    </select>
    <p class="lsf-hint" id="{uid}-profile-hint">
      {#if selectedProfile && selectedProfile.items.length > 0}
        Allows {selectedProfile.items.slice(0, 4).join(', ')}{selectedProfile.items.length > 4
          ? ` and ${selectedProfile.items.length - 4} more`
          : ''}.
      {:else if !loading && profiles.length === 0}
        No quality profiles yet. <a href={resolve('/arr/settings')}>Create one</a>.
      {:else}
        Decides which releases are grabbed and when to upgrade.
      {/if}
    </p>
  </div>
</div>

<style>
  .lsf {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: var(--cui-space-sm);
  }
  .lsf-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .lsf-label {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
  }
  .lsf-select {
    width: 100%;
    min-height: var(--cui-touch-min, 40px);
    padding: 0 0.6rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    text-overflow: ellipsis;
  }
  .lsf-select:focus-visible {
    outline: none;
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }
  .lsf-hint {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
  }
  .lsf-hint.warn {
    color: var(--cui-warning);
  }
  .lsf-hint a {
    color: var(--cui-primary);
  }
</style>
