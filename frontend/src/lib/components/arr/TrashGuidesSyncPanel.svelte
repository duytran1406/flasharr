<script lang="ts">
  import {
    CircleAlert,
    CircleCheck,
    CloudDownload,
    Layers2,
    RefreshCw,
    Sparkles,
    Trash2,
    X,
  } from 'lucide-svelte';
  /**
   * Authentic HolyArrs / Profilarr TRaSH Guides Custom-Format Pack Tile Grid + Modal
   * (`TrashGuidesSyncPanel.svelte`).
   * Renders curated TRaSH custom-format packs as clickable tiles + a `+` Custom JSON /
   * Active Formats tile, opening a focused `<Modal>` for 1-click profile sync & inspection.
   */
  import { onMount } from 'svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import {
    fetchProfileScoringRules,
    fetchTrashPresets,
    saveProfileScoringRules,
    syncTrashPreset,
  } from '$lib/api/p0';
  import type { CustomFormatRuleDto } from '$lib/api/generated/CustomFormatRuleDto';
  import type { ProfileScoringRulesDto } from '$lib/api/generated/ProfileScoringRulesDto';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { TrashGuidePackDto } from '$lib/api/generated/TrashGuidePackDto';
  import { toasts } from '$lib/stores/toasts';
  import { summarizeTrashPackRules } from './arrOpsHelpers';

  interface Props {
    profiles: QualityProfileDto[];
    mediaScope: 'movie' | 'series';
    selectedProfileId?: number | null;
    externalRules?: ProfileScoringRulesDto | null;
    onRulesUpdated?: (profileId: number, rules: ProfileScoringRulesDto) => void;
  }

  let {
    profiles,
    mediaScope,
    selectedProfileId = $bindable<number | null>(null),
    externalRules = null,
    onRulesUpdated,
  }: Props = $props();

  let modalOpen = $state(false);
  let focusedPackId = $state<string | null>(null);
  let presets = $state<TrashGuidePackDto[]>([]);
  let rules = $state<ProfileScoringRulesDto | null>(null);
  let loadingRules = $state(false);
  let syncingPackId = $state<string | null>(null);
  let remoteJsonUrl = $state('');
  let confirmingClear = $state(false);
  let modalFeedback = $state('');
  let modalError = $state('');

  const visiblePresets = $derived(
    presets.filter(
      (p) =>
        p.target_kind === 'all' ||
        p.target_kind === 'both' ||
        p.target_kind === mediaScope ||
        (mediaScope === 'series' && p.target_kind === 'tv'),
    ),
  );

  const selectedProfileName = $derived(
    profiles.find((p) => p.id === selectedProfileId)?.name ?? 'Selected Profile',
  );
  const activeFormats = $derived(rules?.custom_formats ?? []);

  $effect(() => {
    if (profiles.length === 0) {
      selectedProfileId = null;
      rules = null;
      return;
    }
    if (!selectedProfileId || !profiles.some((p) => p.id === selectedProfileId)) {
      selectedProfileId = profiles[0]!.id;
    }
  });

  $effect(() => {
    if (externalRules && externalRules.id === selectedProfileId) {
      rules = externalRules;
    }
  });

  $effect(() => {
    const id = selectedProfileId;
    if (id !== null) {
      void loadRules(id);
    }
  });

  function openPackModal(packId: string | null): void {
    focusedPackId = packId;
    confirmingClear = false;
    modalFeedback = '';
    modalError = '';
    modalOpen = true;
  }

  async function loadRules(profileId: number): Promise<void> {
    loadingRules = true;
    try {
      const loaded = await fetchProfileScoringRules(profileId);
      if (selectedProfileId === profileId) {
        rules = loaded;
        onRulesUpdated?.(profileId, loaded);
      }
    } catch {
      if (selectedProfileId === profileId) rules = null;
    } finally {
      if (selectedProfileId === profileId) loadingRules = false;
    }
  }

  async function handleSyncPack(packId: string | null): Promise<void> {
    if (!selectedProfileId) return;
    modalFeedback = '';
    modalError = '';
    if (!packId && !remoteJsonUrl.trim()) {
      modalError = 'Enter a remote TRaSH Custom Format JSON URL or select a built-in pack.';
      toasts.error(modalError);
      return;
    }
    const targetId = selectedProfileId;
    syncingPackId = packId ?? 'remote';
    try {
      const res = await syncTrashPreset(targetId, {
        pack_id: packId,
        remote_url: packId ? null : remoteJsonUrl.trim(),
        score_override: null,
      });
      rules = res.profile;
      onRulesUpdated?.(targetId, res.profile);
      if (!packId) remoteJsonUrl = '';
      modalFeedback = `Synced ${res.applied_rules} TRaSH format ${res.applied_rules === 1 ? 'rule' : 'rules'} into "${selectedProfileName}".`;
      toasts.success(modalFeedback);
    } catch (err) {
      modalError = err instanceof Error ? err.message : 'TRaSH Guides sync failed.';
      toasts.error(modalError);
    } finally {
      syncingPackId = null;
    }
  }

  async function removeRule(rule: CustomFormatRuleDto): Promise<void> {
    if (!selectedProfileId || !rules) return;
    const targetId = selectedProfileId;
    modalFeedback = '';
    modalError = '';
    const next: ProfileScoringRulesDto = {
      ...rules,
      custom_formats: rules.custom_formats.filter((r) => r.id !== rule.id),
    };
    try {
      const saved = await saveProfileScoringRules(targetId, next);
      rules = saved;
      onRulesUpdated?.(targetId, saved);
      modalFeedback = `Removed custom format "${rule.name}".`;
      toasts.success(modalFeedback);
    } catch (err) {
      modalError = err instanceof Error ? err.message : 'Could not update custom format rules.';
      toasts.error(modalError);
    }
  }

  async function clearAllCustomFormats(): Promise<void> {
    if (!selectedProfileId || !rules || rules.custom_formats.length === 0) return;
    const targetId = selectedProfileId;
    modalFeedback = '';
    modalError = '';
    const next: ProfileScoringRulesDto = {
      ...rules,
      custom_formats: [],
    };
    try {
      const saved = await saveProfileScoringRules(targetId, next);
      rules = saved;
      confirmingClear = false;
      onRulesUpdated?.(targetId, saved);
      modalFeedback = `Cleared synced TRaSH custom formats from "${selectedProfileName}".`;
      toasts.success(modalFeedback);
    } catch (err) {
      confirmingClear = false;
      modalError = err instanceof Error ? err.message : 'Could not clear custom formats.';
      toasts.error(modalError);
    }
  }

  function formatRuleScore(score: number): string {
    if (score <= -9999) return `BLOCK (${score})`;
    return score >= 0 ? `+${score}` : String(score);
  }

  onMount(async () => {
    try {
      presets = await fetchTrashPresets();
    } catch {
      presets = [];
    }
  });
</script>

<div class="trash-card arr-tile-grid" role="group" aria-label="TRaSH Guides custom format packs">
  {#each visiblePresets as pack (pack.id)}
    {@const summary = summarizeTrashPackRules(pack)}
    <button type="button" class="arr-tile" onclick={() => openPackModal(pack.id)}>
      <div class="tile-top">
        <strong class="tile-name">{pack.name}</strong>
        <Badge variant="info" size="xs" text={`${pack.rule_count} CFs`} />
      </div>

      <p class="tile-desc">{pack.description}</p>

      <div class="pack-pills">
        {#each summary.boosts.slice(0, 2) as b (b.id)}
          <span class="mini-pill boost">{b.name} +{b.score}</span>
        {/each}
        {#each summary.blocks.slice(0, 2) as blk (blk.id)}
          <span class="mini-pill block">
            {blk.name}
            {blk.score <= -9999 ? 'BLK' : blk.score}
          </span>
        {/each}
      </div>

      <div class="tile-foot">
        <span>Target: <b>{selectedProfileName}</b></span>
        <span class="sync-cta">Sync Pack →</span>
      </div>
    </button>
  {/each}

  <button
    type="button"
    class="arr-add-tile"
    disabled={profiles.length === 0}
    aria-label="Inspect synced custom formats or import TRaSH JSON URL"
    onclick={() => openPackModal(null)}
  >
    <span class="add-plus"><Sparkles size={24} aria-hidden="true" /></span>
    <strong>
      {activeFormats.length > 0
        ? `${activeFormats.length} Active Custom Formats`
        : 'Import TRaSH JSON / Rules'}
    </strong>
    <span class="add-hint">
      {activeFormats.length > 0
        ? `On ${selectedProfileName} · Inspect or add URL`
        : 'Sync community packs or remote GitHub CF JSON'}
    </span>
  </button>
</div>

<Modal
  open={modalOpen}
  onClose={() => {
    if (syncingPackId === null) modalOpen = false;
  }}
  maxWidth="860px"
  accent="var(--cui-primary)"
  ariaLabel="1-Click TRaSH Guides Custom-Format Sync"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><Sparkles size={18} aria-hidden="true" /></span>
          <h3>HolyArrs · 1-Click TRaSH Guides Custom-Format Sync</h3>
          {#if rules}
            <Badge variant="primary" size="xs">{rules.custom_formats.length} FORMAT RULES</Badge>
          {/if}
        </div>
        <p class="modal-sub">
          Merge community custom formats into your target Quality Profile without overwriting your
          Vietnamese language weights.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close TRaSH Guides sync dialog"
        disabled={syncingPackId !== null}
        onclick={() => (modalOpen = false)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <div class="modal-stack">
    <div class="profile-bar">
      <label class="field-wrap" for="trash-target-profile">
        <span>TARGET QUALITY PROFILE</span>
        <select id="trash-target-profile" bind:value={selectedProfileId}>
          {#each profiles as prof (prof.id)}
            <option value={prof.id}>{prof.name}</option>
          {/each}
        </select>
      </label>
    </div>

    {#if modalError}
      <div class="modal-notice is-error" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{modalError}</span>
      </div>
    {:else if modalFeedback}
      <div class="modal-notice is-ok" role="status">
        <CircleCheck size={16} aria-hidden="true" />
        <span>{modalFeedback}</span>
      </div>
    {/if}

    <div class="pack-grid">
      {#each visiblePresets as pack (pack.id)}
        {@const summary = summarizeTrashPackRules(pack)}
        <article class="pack-tile" class:is-focused={focusedPackId === pack.id}>
          <div class="pack-main">
            <div class="pack-top">
              <strong>{pack.name}</strong>
              <Badge variant="info" size="xs">{pack.rule_count} RULES</Badge>
            </div>
            <p class="pack-desc">{pack.description}</p>

            {#if summary.boosts.length > 0 || summary.blocks.length > 0}
              <div class="pack-preview">
                {#if summary.boosts.length > 0}
                  <div class="preview-group">
                    <span class="preview-tag boost">Prefers:</span>
                    {#each summary.boosts.slice(0, 3) as b (b.id)}
                      <span class="preview-chip boost">{b.name} +{b.score}</span>
                    {/each}
                  </div>
                {/if}
                {#if summary.blocks.length > 0}
                  <div class="preview-group">
                    <span class="preview-tag block">Blocks:</span>
                    {#each summary.blocks.slice(0, 3) as blk (blk.id)}
                      <span class="preview-chip block">
                        {blk.name} ({blk.score <= -9999 ? 'Blocked' : blk.score})
                      </span>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          </div>

          <Button
            variant="primary"
            size="sm"
            loading={syncingPackId === pack.id}
            disabled={!selectedProfileId || syncingPackId !== null}
            onclick={() => void handleSyncPack(pack.id)}
            ><RefreshCw size={16} aria-hidden="true" />
            1-Click Sync Pack
          </Button>
        </article>
      {/each}
    </div>

    {#if loadingRules}
      <p class="rules-empty">Loading active custom format rules…</p>
    {:else if rules && rules.custom_formats.length > 0}
      <div class="active-rules-block">
        <span class="active-rules-label">
          ACTIVE CUSTOM FORMATS ON {selectedProfileName.toUpperCase()} ({rules.custom_formats
            .length})
        </span>
        <div class="rules-list" aria-label="Active custom format rules">
          {#each rules.custom_formats as cf (cf.id)}
            <div class="rule-chip" class:is-block={cf.score < 0}>
              <span class="rule-name">{cf.name}</span>
              <span class="rule-score" class:neg={cf.score < 0}>
                {formatRuleScore(cf.score)}
              </span>
              <button
                type="button"
                class="rule-del"
                aria-label={`Remove ${cf.name}`}
                title={`Remove ${cf.name}`}
                onclick={() => void removeRule(cf)}
              >
                ×
              </button>
            </div>
          {/each}
        </div>
      </div>
    {:else}
      <p class="rules-empty">
        No TRaSH custom format packs synced to <strong>{selectedProfileName}</strong> yet.
      </p>
    {/if}

    <div class="remote-import-box">
      <span class="active-rules-label">IMPORT CUSTOM TRASH GITHUB JSON URL</span>
      <div class="remote-sync-row">
        <input
          type="url"
          placeholder="https://raw.githubusercontent.com/TRaSH-Guides/Guides/master/docs/json/radarr/cf/..."
          aria-label="Remote TRaSH Custom Format JSON URL"
          bind:value={remoteJsonUrl}
        />
        <Button
          variant="secondary"
          size="sm"
          loading={syncingPackId === 'remote'}
          disabled={!selectedProfileId || !remoteJsonUrl.trim() || syncingPackId !== null}
          onclick={() => void handleSyncPack(null)}
          ><CloudDownload size={16} aria-hidden="true" />
          Import URL
        </Button>
      </div>
    </div>
  </div>

  {#snippet footer()}
    <div class="arr-modal-footer">
      <div class="footer-left">
        {#if rules && rules.custom_formats.length > 0}
          {#if confirmingClear}
            <Button
              variant="danger"
              size="sm"
              disabled={syncingPackId !== null}
              onclick={() => void clearAllCustomFormats()}
              ><Trash2 size={16} aria-hidden="true" />
              Confirm Clear ({rules.custom_formats.length})
            </Button>
            <Button
              variant="ghost"
              size="sm"
              disabled={syncingPackId !== null}
              onclick={() => (confirmingClear = false)}
            >
              Keep
            </Button>
          {:else}
            <Button
              variant="danger"
              size="sm"
              disabled={syncingPackId !== null}
              onclick={() => (confirmingClear = true)}
              ><Layers2 size={16} aria-hidden="true" />
              Clear All ({rules.custom_formats.length})
            </Button>
          {/if}
        {/if}
      </div>
      <div class="footer-right">
        <Button
          variant="primary"
          size="sm"
          disabled={syncingPackId !== null}
          onclick={() => (modalOpen = false)}
        >
          Close
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .arr-tile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 265px), 1fr));
    gap: var(--cui-space-sm);
  }

  .arr-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    align-items: stretch;
    gap: 0.5rem;
    min-height: 140px;
    padding: 0.85rem 1rem 0.7rem;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    color: inherit;
    text-align: start;
    cursor: pointer;
    min-width: 0;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-tile:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-glass));
  }

  .tile-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .tile-name {
    font-family: var(--cui-font-heading);
    font-size: 0.92rem;
    color: var(--cui-text-primary);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tile-desc {
    margin: 0;
    font-size: 0.72rem;
    line-height: 1.4;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .pack-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .mini-pill {
    padding: 1px 6px;
    border-radius: var(--cui-radius-sm);
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
  }

  .mini-pill.boost {
    background: color-mix(in srgb, var(--cui-secondary) 11%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 28%, transparent);
    color: var(--cui-secondary);
  }

  .mini-pill.block {
    background: color-mix(in srgb, var(--cui-danger) 11%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 28%, transparent);
    color: var(--cui-danger);
  }

  .tile-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding-top: 0.45rem;
    border-top: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
  }

  .tile-foot b {
    color: var(--cui-text-secondary);
  }

  .sync-cta {
    color: var(--cui-primary);
    font-weight: 700;
  }

  .arr-add-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 140px;
    padding: var(--cui-space-md);
    border-radius: var(--cui-radius-md);
    border: 1px dashed color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-surface-2) 55%, transparent);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-add-tile:hover:not(:disabled) {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
  }

  .add-plus {
    font-size: 1.5rem;
    color: var(--cui-primary);
  }

  .arr-add-tile strong {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .add-hint {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    text-align: center;
  }

  /* ── Modal ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-title-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.25rem;
  }

  .modal-title-line h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .modal-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .profile-bar {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.75rem;
  }

  .field-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    min-width: 240px;
  }

  .field-wrap span,
  .active-rules-label {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .field-wrap select,
  .remote-sync-row input {
    min-height: 40px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }

  .field-wrap select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  .pack-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 240px), 1fr));
    gap: 0.75rem;
  }

  .modal-notice {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    font-size: var(--cui-text-xs);
  }

  .modal-notice :global(svg) {
    flex-shrink: 0;
  }

  .modal-notice.is-error {
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .modal-notice.is-ok {
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .pack-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.7rem;
    padding: 0.9rem;
    border-radius: var(--cui-radius-surface, 10px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .pack-tile.is-focused {
    border-color: color-mix(in srgb, var(--cui-primary) 55%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-2));
  }

  .pack-main {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .pack-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .pack-desc {
    margin: 0;
    font-size: 0.73rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .pack-preview {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding-top: 6px;
    border-top: 1px solid var(--cui-glass-border);
  }

  .preview-group {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
  }

  .preview-tag {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 800;
    text-transform: uppercase;
  }

  .preview-tag.boost {
    color: var(--cui-secondary);
  }

  .preview-tag.block {
    color: var(--cui-danger);
  }

  .preview-chip {
    padding: 1px 6px;
    border-radius: var(--cui-radius-sm);
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
  }

  .preview-chip.boost {
    background: color-mix(in srgb, var(--cui-secondary) 11%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 28%, transparent);
    color: var(--cui-secondary);
  }

  .preview-chip.block {
    background: color-mix(in srgb, var(--cui-danger) 11%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 30%, transparent);
    color: var(--cui-danger);
  }

  .active-rules-block,
  .remote-import-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 0.5rem;
    border-top: 1px solid var(--cui-glass-border);
  }

  .rules-list {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .rule-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.25rem 0.6rem;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-size: 0.72rem;
  }

  .rule-chip.is-block {
    border-color: color-mix(in srgb, var(--cui-danger) 32%, var(--cui-glass-border));
  }

  .rule-name {
    color: var(--cui-text-primary);
    font-weight: 600;
  }

  .rule-score {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 800;
    color: var(--cui-secondary);
  }

  .rule-score.neg {
    color: var(--cui-danger);
  }

  .rule-del {
    border: 0;
    background: transparent;
    color: var(--cui-text-tertiary);
    font-size: 0.95rem;
    line-height: 1;
    cursor: pointer;
    padding: 2px 4px;
  }

  .rule-del:hover {
    color: var(--cui-danger);
  }

  .rules-empty {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .rules-empty strong {
    color: var(--cui-text-primary);
  }

  .remote-sync-row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .remote-sync-row input {
    flex: 1 1 220px;
    min-width: 0;
  }

  .arr-modal-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    width: 100%;
  }

  .footer-left,
  .footer-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  @media (prefers-reduced-motion: reduce) {
    .arr-tile,
    .arr-add-tile {
      transition: none;
    }
  }
</style>
