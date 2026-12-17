<script lang="ts">
  import { onMount } from 'svelte';
  import { Badge, Button } from '@media-set/core-ui';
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

  interface Props {
    profiles: QualityProfileDto[];
    mediaScope: 'movie' | 'series';
  }

  let { profiles, mediaScope }: Props = $props();

  let presets = $state<TrashGuidePackDto[]>([]);
  let selectedProfileId = $state<number | null>(null);
  let rules = $state<ProfileScoringRulesDto | null>(null);
  let loadingRules = $state(false);
  let syncingPackId = $state<string | null>(null);
  let remoteJsonUrl = $state('');

  const visiblePresets = $derived(
    presets.filter(
      (p) =>
        p.target_kind === 'all' ||
        p.target_kind === 'both' ||
        p.target_kind === mediaScope ||
        (mediaScope === 'series' && p.target_kind === 'tv'),
    ),
  );

  $effect(() => {
    if (profiles.length === 0) {
      selectedProfileId = null;
      rules = null;
      return;
    }
    if (!selectedProfileId || !profiles.some((p) => p.id === selectedProfileId)) {
      selectedProfileId = profiles[0].id;
    }
  });

  $effect(() => {
    const id = selectedProfileId;
    if (id !== null) {
      void loadRules(id);
    }
  });

  async function loadRules(profileId: number) {
    loadingRules = true;
    try {
      rules = await fetchProfileScoringRules(profileId);
    } catch {
      rules = null;
    } finally {
      loadingRules = false;
    }
  }

  async function handleSyncPack(packId: string | null) {
    if (!selectedProfileId) return;
    if (!packId && !remoteJsonUrl.trim()) {
      toasts.error('Enter a remote TRaSH JSON URL or choose a built-in pack.');
      return;
    }
    syncingPackId = packId ?? 'remote';
    try {
      const res = await syncTrashPreset(selectedProfileId, {
        pack_id: packId,
        remote_url: packId ? null : remoteJsonUrl.trim(),
        score_override: null,
      });
      rules = res.profile;
      if (!packId) remoteJsonUrl = '';
      toasts.success(
        `Applied ${res.applied_rules} TRaSH custom format rule(s) (${res.profile.custom_formats.length} active).`,
      );
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'TRaSH Guides sync failed.');
    } finally {
      syncingPackId = null;
    }
  }

  async function removeRule(rule: CustomFormatRuleDto) {
    if (!selectedProfileId || !rules) return;
    const next: ProfileScoringRulesDto = {
      ...rules,
      custom_formats: rules.custom_formats.filter((r) => r.id !== rule.id),
    };
    try {
      rules = await saveProfileScoringRules(selectedProfileId, next);
      toasts.success(`Removed custom format "${rule.name}".`);
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to update custom format rules.');
    }
  }

  onMount(async () => {
    try {
      presets = await fetchTrashPresets();
    } catch {
      presets = [];
    }
  });
</script>

<section class="bento-card trash-card" aria-labelledby="trash-sync-heading">
  <div class="bento-head cyan-accent trash-head">
    <div class="head-left">
      <span class="material-icons" aria-hidden="true">auto_awesome</span>
      <h3 id="trash-sync-heading">1-CLICK TRASH GUIDES CUSTOM-FORMAT SCORE SYNC</h3>
    </div>
    {#if rules}
      <Badge variant="primary" size="xs">{rules.custom_formats.length} FORMAT RULES</Badge>
    {/if}
  </div>

  <div class="trash-body">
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

    <div class="pack-grid">
      {#each visiblePresets as pack (pack.id)}
        <article class="pack-tile">
          <div class="pack-top">
            <strong>{pack.name}</strong>
            <Badge variant="info" size="xs">{pack.rule_count} RULES</Badge>
          </div>
          <p>{pack.description}</p>
          <Button
            variant="primary"
            size="sm"
            icon="sync"
            loading={syncingPackId === pack.id}
            disabled={!selectedProfileId || syncingPackId !== null}
            onclick={() => void handleSyncPack(pack.id)}
          >
            1-Click Sync Pack
          </Button>
        </article>
      {/each}
    </div>

    <div class="remote-sync-row">
      <input
        type="url"
        placeholder="Optional remote TRaSH Custom Format JSON URL (https://raw.githubusercontent.com/...)"
        aria-label="Remote TRaSH Custom Format JSON URL"
        bind:value={remoteJsonUrl}
      />
      <Button
        variant="ghost"
        size="sm"
        icon="cloud_download"
        loading={syncingPackId === 'remote'}
        disabled={!selectedProfileId || !remoteJsonUrl.trim() || syncingPackId !== null}
        onclick={() => void handleSyncPack(null)}
      >
        Import URL
      </Button>
    </div>

    {#if loadingRules}
      <p class="rules-empty">Loading profile scoring rules...</p>
    {:else if rules && rules.custom_formats.length > 0}
      <div class="rules-list" aria-label="Active custom format rules">
        {#each rules.custom_formats as cf (cf.id)}
          <div class="rule-chip">
            <span class="rule-name">{cf.name}</span>
            <span class="rule-score" class:neg={cf.score < 0}>
              {cf.score >= 0 ? `+${cf.score}` : cf.score}
            </span>
            <button
              type="button"
              class="rule-del"
              aria-label={`Remove ${cf.name}`}
              onclick={() => void removeRule(cf)}
            >
              ×
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</section>

<style>
  .trash-card {
    margin-top: var(--cui-space-md);
  }

  .trash-head {
    justify-content: space-between;
  }

  .head-left {
    display: flex;
    align-items: center;
    gap: 0.55rem;
  }

  .trash-body {
    position: relative;
    z-index: 1;
    padding: 1rem 1.15rem;
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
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
  }

  .field-wrap span {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .field-wrap select,
  .remote-sync-row input {
    height: 38px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: 0.78rem;
  }

  .pack-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(230px, 1fr));
    gap: 0.75rem;
  }

  .pack-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.55rem;
    padding: 0.85rem;
    border-radius: var(--cui-radius-surface, 10px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .pack-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
    font-size: 0.82rem;
    color: var(--cui-text-primary);
  }

  .pack-tile p {
    margin: 0;
    font-size: 0.73rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
    flex: 1;
  }

  .remote-sync-row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .remote-sync-row input {
    flex: 1;
    min-width: 220px;
  }

  .rules-list {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    padding-top: 0.4rem;
    border-top: 1px solid var(--cui-glass-border);
  }

  .rule-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.25rem 0.55rem;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-size: 0.7rem;
  }

  .rule-name {
    color: var(--cui-text-primary);
    font-weight: 600;
  }

  .rule-score {
    font-family: var(--cui-font-mono);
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
    font-size: 0.9rem;
    line-height: 1;
    cursor: pointer;
    padding: 0 2px;
  }

  .rule-del:hover {
    color: var(--cui-danger);
  }

  .rules-empty {
    margin: 0;
    font-size: 0.75rem;
    color: var(--cui-text-tertiary);
  }
</style>
