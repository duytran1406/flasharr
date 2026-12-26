<script lang="ts">
  import { Badge, Button, Modal, Tag } from '@media-set/core-ui';
  import {
    AlertTriangle,
    ArrowRight,
    Check,
    Copy,
    RefreshCw,
    Replace,
    Scale,
    SkipForward,
    Trash2,
    X,
  } from 'lucide-svelte';
  import type { AcquisitionEvaluationDto } from '$lib/api/generated/AcquisitionEvaluationDto';
  import type { ConflictResolutionDto } from '$lib/api/generated/ConflictResolutionDto';
  import type { ConflictVerdictDto } from '$lib/api/generated/ConflictVerdictDto';
  import type { FileMediaSnapshotDto } from '$lib/api/generated/FileMediaSnapshotDto';
  import type { FileResolutionDecisionDto } from '$lib/api/generated/FileResolutionDecisionDto';
  import {
    downloadStore,
    formatBytes,
    type DownloadTask,
  } from '$lib/stores/downloads.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';

  interface Props {
    task: DownloadTask | null;
    readOnly?: boolean;
    onClose: () => void;
    onResolved?: () => void;
    onRequestDelete?: (task: DownloadTask) => void;
  }

  let { task, readOnly = false, onClose, onResolved, onRequestDelete }: Props = $props();

  let loading = $state(false);
  let submitting = $state(false);
  let error = $state<string | null>(null);
  let evaluation = $state<AcquisitionEvaluationDto | null>(null);
  let decisions = $state<Record<string, ConflictResolutionDto>>({});

  let loadedTaskId: string | null = null;

  async function loadEvaluation(id: string) {
    loading = true;
    error = null;
    evaluation = null;
    decisions = {};
    try {
      const result = await downloadStore.evaluateDownload(id);
      if (task?.id !== id) return;
      evaluation = result;
      const initial: Record<string, ConflictResolutionDto> = {};
      for (const conflict of result.conflicts) {
        if (!conflict.source_exists) {
          initial[conflict.file_name] = 'skip';
        } else if (conflict.current_resolution) {
          initial[conflict.file_name] = conflict.current_resolution;
        } else if (conflict.comparison.recommendation === 'overwrite') {
          initial[conflict.file_name] = 'overwrite';
        } else if (conflict.comparison.recommendation === 'skip') {
          initial[conflict.file_name] = 'skip';
        }
      }
      decisions = initial;
    } catch (err) {
      if (task?.id !== id) return;
      error = err instanceof Error ? err.message : 'Failed to evaluate download conflict';
    } finally {
      if (task?.id === id) loading = false;
    }
  }

  $effect(() => {
    const id = task?.id ?? null;
    if (!id) {
      loadedTaskId = null;
      evaluation = null;
      error = null;
      decisions = {};
      return;
    }
    if (id !== loadedTaskId) {
      loadedTaskId = id;
      void loadEvaluation(id);
    }
  });

  function setDecision(fileName: string, action: ConflictResolutionDto) {
    decisions = { ...decisions, [fileName]: action };
  }

  function applyRecommended() {
    if (!evaluation) return;
    const next: Record<string, ConflictResolutionDto> = {};
    for (const conflict of evaluation.conflicts) {
      if (!conflict.source_exists) {
        next[conflict.file_name] = 'skip';
      } else if (conflict.comparison.recommendation === 'overwrite') {
        next[conflict.file_name] = 'overwrite';
      } else {
        next[conflict.file_name] = 'skip';
      }
    }
    decisions = next;
  }

  function setAllDecisions(action: ConflictResolutionDto) {
    if (!evaluation) return;
    const next: Record<string, ConflictResolutionDto> = {};
    for (const conflict of evaluation.conflicts) {
      next[conflict.file_name] =
        action === 'overwrite' && !conflict.source_exists ? 'skip' : action;
    }
    decisions = next;
  }

  let conflicts = $derived(evaluation?.conflicts ?? []);
  let decidedCount = $derived(
    conflicts.filter((c) => decisions[c.file_name] === 'overwrite' || decisions[c.file_name] === 'skip')
      .length,
  );
  let allDecided = $derived(conflicts.length > 0 && decidedCount === conflicts.length);
  let canSubmit = $derived(
    Boolean(evaluation?.can_resolve && allDecided && !submitting && !readOnly),
  );

  let submitLabel = $derived.by(() => {
    if (submitting) return 'Applying...';
    if (conflicts.length === 1) {
      const action = decisions[conflicts[0]!.file_name];
      if (action === 'overwrite') return 'Overwrite & Import';
      if (action === 'skip') return 'Skip & Keep Existing';
      return 'Choose Action';
    }
    return `Apply Decisions (${decidedCount}/${conflicts.length})`;
  });

  function verdictBadge(verdict: ConflictVerdictDto): {
    tone: 'success' | 'warning' | 'danger' | 'info' | 'neutral' | 'accent';
    label: string;
  } {
    switch (verdict) {
      case 'upgrade':
        return { tone: 'success', label: 'UPGRADE' };
      case 'better_custom_format':
        return { tone: 'accent', label: 'BETTER FORMAT' };
      case 'additional_episodes':
        return { tone: 'info', label: 'EXTRA EPISODES' };
      case 'downgrade':
        return { tone: 'danger', label: 'DOWNGRADE' };
      case 'untracked_existing':
        return { tone: 'warning', label: 'UNTRACKED' };
      case 'same_quality':
        return { tone: 'neutral', label: 'SAME QUALITY' };
      default:
        return { tone: 'neutral', label: 'UNKNOWN' };
    }
  }

  function formatDeltaBytes(delta: number | null): string {
    if (delta === null || delta === 0) return 'Same size';
    const sign = delta > 0 ? '+' : '−';
    return `${sign}${formatBytes(Math.abs(delta))}`;
  }

  function formatScoreDelta(delta: number | null): string {
    if (delta === null) return '—';
    if (delta === 0) return '0';
    return delta > 0 ? `+${delta}` : `${delta}`;
  }

  function formatVideoLine(s: FileMediaSnapshotDto): string {
    const parts = [s.resolution, s.video_codec, s.container].filter(Boolean);
    if (s.hdr_flags.length > 0) parts.push(s.hdr_flags.join(' '));
    return parts.length > 0 ? parts.join(' · ') : '—';
  }

  function formatAudioLine(s: FileMediaSnapshotDto): string {
    const parts: string[] = [];
    if (s.audio_codec) parts.push(s.audio_codec);
    if (s.audio_channels) parts.push(`${s.audio_channels}ch`);
    return parts.length > 0 ? parts.join(' · ') : '—';
  }

  function formatImportedDate(ms: number | null): string {
    if (!ms) return '—';
    const d = new Date(ms);
    if (Number.isNaN(d.getTime())) return '—';
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  }

  async function handleSubmit() {
    if (!task || !evaluation || !canSubmit) return;
    submitting = true;
    const payload: FileResolutionDecisionDto[] = evaluation.conflicts.map((c) => ({
      file_name: c.file_name,
      action: decisions[c.file_name]!,
    }));
    const res = await downloadStore.resolveDownloadEvaluation(task.id, payload);
    submitting = false;
    if (res.success) {
      onResolved?.();
      onClose();
    }
  }

  async function handleRetryPlacement() {
    if (!task || submitting || readOnly) return;
    submitting = true;
    const res = await downloadStore.retryPlacement(task.id);
    submitting = false;
    if (res.success) {
      onResolved?.();
      onClose();
    }
  }
</script>

<Modal
  open={Boolean(task)}
  onClose={onClose}
  maxWidth="820px"
  accent="var(--cui-warning)"
  ariaLabel="Evaluate Download Conflict"
>
  {#snippet header()}
    <div class="ev-head">
      <div class="ev-icon-box" aria-hidden="true">
        <Scale size={18} />
      </div>
      <div class="ev-head-copy">
        <h3 class="modal-title ev-title">Evaluate Download</h3>
        {#if task}
          <span class="ev-subtitle" title={task.filename}>{task.filename}</span>
        {/if}
      </div>
      {#if evaluation?.quality_profile}
        <div class="ev-profile-pill">
          <Badge tone="info" size="xs" text={`Profile: ${evaluation.quality_profile.name}`} />
          <span class="ev-profile-meta mono">
            Cutoff: {evaluation.quality_profile.cutoff_quality} · Upgrades
            {evaluation.quality_profile.upgrade_allowed ? 'On' : 'Off'}
          </span>
        </div>
      {/if}
    </div>
    <button type="button" class="cui-icon-button" onclick={onClose} aria-label="Close">
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="ev-body">
    {#if loading}
      <div class="ev-state">
        <span class="ev-state-title">Inspecting existing file & quality profile...</span>
        <span class="ev-state-sub">Comparing container headers, size, and episode coverage.</span>
      </div>
    {:else if error}
      <div class="ev-alert ev-alert--danger" role="alert">
        <AlertTriangle size={16} aria-hidden="true" />
        <span>{error}</span>
        {#if task}
          <Button variant="secondary" size="sm" onclick={() => loadEvaluation(task.id)}>
            <RefreshCw size={14} aria-hidden="true" /> Retry
          </Button>
        {/if}
      </div>
    {:else if evaluation}
      {#if evaluation.cannot_resolve_reason}
        <div class="ev-alert ev-alert--warn" role="status">
          <AlertTriangle size={16} aria-hidden="true" />
          <span>{evaluation.cannot_resolve_reason}</span>
        </div>
      {/if}

      <div class="ev-summary-bar">
        <div class="ev-summary-counts">
          <Badge
            tone={conflicts.length > 0 ? 'warning' : 'success'}
            size="xs"
            text={`${conflicts.length} ${conflicts.length === 1 ? 'CONFLICT' : 'CONFLICTS'}`}
          />
          {#if evaluation.ready_files > 0}
            <span class="ev-count-note mono">{evaluation.ready_files} ready</span>
          {/if}
          {#if evaluation.already_placed_files > 0}
            <span class="ev-count-note mono">{evaluation.already_placed_files} placed</span>
          {/if}
          {#if evaluation.skipped_files > 0}
            <span class="ev-count-note mono">{evaluation.skipped_files} skipped</span>
          {/if}
        </div>
        {#if conflicts.length > 1 && !readOnly}
          <div class="ev-bulk-actions">
            <Button variant="ghost" size="sm" onclick={applyRecommended}>Apply Recommended</Button>
            <Button variant="ghost" size="sm" onclick={() => setAllDecisions('overwrite')}>
              Overwrite All
            </Button>
            <Button variant="ghost" size="sm" onclick={() => setAllDecisions('skip')}>
              Skip All
            </Button>
          </div>
        {/if}
      </div>

      {#if conflicts.length === 0}
        <div class="ev-empty">
          <span class="ev-state-title">No destination conflicts found on disk.</span>
          <span class="ev-state-sub">
            The existing file may have been removed. Retry placement to move the downloaded file
            into your Library.
          </span>
          {#if !readOnly}
            <Button variant="primary" size="sm" onclick={handleRetryPlacement} disabled={submitting}>
              <RefreshCw size={14} aria-hidden="true" /> Retry Placement
            </Button>
          {/if}
        </div>
      {:else}
        <div class="ev-list">
          {#each conflicts as conflict (conflict.file_name)}
            {@const vb = verdictBadge(conflict.comparison.verdict)}
            {@const chosen = decisions[conflict.file_name]}
            <section class="ev-conflict" aria-label={conflict.file_name}>
              <div class="ev-conflict-head">
                <div class="ev-conflict-title">
                  {#if conflict.episode_label}
                    <Tag variant="format" size="xs" label={conflict.episode_label} />
                  {/if}
                  <Badge tone={vb.tone} size="xs" text={vb.label} />
                  {#if conflict.comparison.covers_additional_episodes.length > 0}
                    <Badge
                      tone="info"
                      size="xs"
                      text={`+${conflict.comparison.covers_additional_episodes
                        .map((e) => `E${String(e).padStart(2, '0')}`)
                        .join(', ')}`}
                    />
                  {/if}
                  <span class="ev-delta mono">{formatDeltaBytes(conflict.comparison.size_delta_bytes)}</span>
                  <span class="ev-delta mono">
                    Score {formatScoreDelta(conflict.comparison.score_delta)}
                  </span>
                </div>
                <div class="ev-path-row">
                  <span class="ev-path mono" title={conflict.target_path}>
                    {conflict.target_path}
                  </span>
                  <button
                    type="button"
                    class="ev-copy-btn"
                    title="Copy target path"
                    aria-label="Copy target path"
                    onclick={() =>
                      copyToClipboard(conflict.target_path).then((ok) =>
                        ok ? toasts.success('Path copied') : toasts.error('Failed to copy path'),
                      )}
                  >
                    <Copy size={13} aria-hidden="true" />
                  </button>
                </div>
              </div>

              <p class="ev-reason-summary">{conflict.comparison.summary}</p>
              {#if conflict.comparison.profile_reasons.length > 0}
                <ul class="ev-reasons">
                  {#each conflict.comparison.profile_reasons as reason (reason)}
                    <li>{reason}</li>
                  {/each}
                </ul>
              {/if}

              <div class="ev-compare-grid">
                {@render snapshotColumn('Existing in Library', conflict.existing, true, true)}
                <div class="ev-compare-arrow" aria-hidden="true">
                  <ArrowRight size={16} />
                </div>
                {@render snapshotColumn(
                  'Incoming Download',
                  conflict.incoming,
                  false,
                  conflict.source_exists,
                )}
              </div>

              <div class="ev-decision-row">
                <button
                  type="button"
                  class="ev-choice ev-choice--overwrite"
                  class:active={chosen === 'overwrite'}
                  disabled={readOnly || !conflict.source_exists}
                  onclick={() => setDecision(conflict.file_name, 'overwrite')}
                >
                  <Replace size={14} aria-hidden="true" />
                  <span>Overwrite Existing</span>
                  {#if conflict.comparison.recommendation === 'overwrite' && conflict.source_exists}
                    <span class="ev-rec-tag">Recommended</span>
                  {/if}
                  {#if chosen === 'overwrite'}
                    <Check size={14} aria-hidden="true" />
                  {/if}
                </button>
                <button
                  type="button"
                  class="ev-choice ev-choice--skip"
                  class:active={chosen === 'skip'}
                  disabled={readOnly}
                  onclick={() => setDecision(conflict.file_name, 'skip')}
                >
                  <SkipForward size={14} aria-hidden="true" />
                  <span>Skip & Keep Existing</span>
                  {#if conflict.comparison.recommendation === 'skip' || !conflict.source_exists}
                    <span class="ev-rec-tag">Recommended</span>
                  {/if}
                  {#if chosen === 'skip'}
                    <Check size={14} aria-hidden="true" />
                  {/if}
                </button>
              </div>
            </section>
          {/each}
        </div>
      {/if}
    {/if}
  </div>

  {#snippet footer()}
    <div class="ev-footer">
      <div class="ev-footer-left">
        {#if task && !readOnly && onRequestDelete}
          <Button variant="ghost" size="sm" onclick={() => onRequestDelete(task)}>
            <Trash2 size={14} aria-hidden="true" /> Delete Download
          </Button>
        {/if}
      </div>
      <div class="ev-footer-right">
        <Button variant="secondary" size="sm" onclick={onClose}>Cancel</Button>
        {#if conflicts.length > 0 && !readOnly}
          <Button variant="primary" size="sm" disabled={!canSubmit} onclick={handleSubmit}>
            {submitLabel}
          </Button>
        {/if}
      </div>
    </div>
  {/snippet}
</Modal>

{#snippet snapshotColumn(
  heading: string,
  snap: FileMediaSnapshotDto,
  isExisting: boolean,
  filePresent: boolean,
)}
  <div class="ev-side" class:is-missing={!filePresent}>
    <div class="ev-side-head">
      <span class="ev-side-label">{heading}</span>
      {#if isExisting}
        <Badge
          tone={snap.tracked_in_library ? 'success' : 'warning'}
          size="xs"
          text={snap.tracked_in_library ? 'TRACKED' : 'UNTRACKED'}
        />
      {:else}
        <Badge
          tone={filePresent ? 'info' : 'danger'}
          size="xs"
          text={filePresent ? 'ON DISK' : 'MISSING'}
        />
      {/if}
    </div>
    <div class="ev-side-release" title={snap.original_release || snap.file_name}>
      {snap.original_release || snap.file_name}
    </div>
    <dl class="ev-specs">
      <div>
        <dt>Quality</dt>
        <dd class="mono">
          {snap.quality_name || 'Unknown'}
          {#if snap.total_score !== null}
            <span class="ev-score">({snap.total_score} pts)</span>
          {/if}
        </dd>
      </div>
      <div>
        <dt>Size</dt>
        <dd class="mono">{snap.size_bytes != null ? formatBytes(snap.size_bytes) : '—'}</dd>
      </div>
      <div>
        <dt>Video</dt>
        <dd class="mono">{formatVideoLine(snap)}</dd>
      </div>
      <div>
        <dt>Audio</dt>
        <dd class="mono">{formatAudioLine(snap)}</dd>
      </div>
      <div>
        <dt>Languages</dt>
        <dd>{snap.languages.length > 0 ? snap.languages.join(', ') : '—'}</dd>
      </div>
      <div>
        <dt>Group</dt>
        <dd class="mono">{snap.release_group || '—'}</dd>
      </div>
      {#if isExisting}
        <div>
          <dt>Cutoff</dt>
          <dd>{snap.cutoff_met === null ? '—' : snap.cutoff_met ? 'Met' : 'Unmet'}</dd>
        </div>
        <div>
          <dt>Imported</dt>
          <dd class="mono">{formatImportedDate(snap.imported_at)}</dd>
        </div>
      {/if}
    </dl>
  </div>
{/snippet}

<style>
  .ev-head {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: 1;
    min-width: 0;
    flex-wrap: wrap;
  }

  .ev-icon-box {
    flex: none;
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    color: var(--cui-warning);
    border: 1px solid color-mix(in srgb, var(--cui-warning) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-warning) 10%, var(--cui-surface-2));
  }

  .ev-head-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 180px;
  }

  .ev-title {
    margin: 0;
  }

  .ev-subtitle {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ev-profile-pill {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 3px;
  }

  .ev-profile-meta {
    font-size: 0.66rem;
    color: var(--cui-text-tertiary);
  }

  .ev-body {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .ev-state,
  .ev-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 28px 16px;
    text-align: center;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
  }

  .ev-state-title {
    font-size: 0.88rem;
    font-weight: 600;
    color: var(--cui-text-primary);
  }

  .ev-state-sub {
    font-size: 0.76rem;
    color: var(--cui-text-secondary);
    max-width: 460px;
  }

  .ev-alert {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    font-size: 0.78rem;
    border: 1px solid var(--cui-line);
  }

  .ev-alert--danger {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-2));
  }

  .ev-alert--warn {
    color: var(--cui-warning);
    border-color: color-mix(in srgb, var(--cui-warning) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-warning) 8%, var(--cui-surface-2));
  }

  .ev-summary-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--cui-line);
  }

  .ev-summary-counts,
  .ev-bulk-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .ev-count-note {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .ev-list {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .ev-conflict {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-bottom: 16px;
    border-bottom: 1px solid var(--cui-line);
  }

  .ev-conflict:last-child {
    padding-bottom: 0;
    border-bottom: 0;
  }

  .ev-conflict-head {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .ev-conflict-title {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .ev-delta {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .ev-path-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .ev-path {
    font-size: 0.72rem;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ev-copy-btn {
    flex: none;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .ev-copy-btn:hover {
    color: var(--cui-primary);
  }

  .ev-reason-summary {
    margin: 0;
    font-size: 0.8rem;
    color: var(--cui-text-primary);
  }

  .ev-reasons {
    margin: 0;
    padding-inline-start: 18px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .ev-compare-grid {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    gap: 12px;
    align-items: stretch;
  }

  .ev-compare-arrow {
    display: grid;
    place-items: center;
    color: var(--cui-primary);
    opacity: 0.75;
  }

  .ev-side {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    min-width: 0;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
  }

  .ev-side.is-missing {
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-line));
  }

  .ev-side-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .ev-side-label {
    font: 700 0.66rem / 1 var(--cui-font-mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .ev-side-release {
    font-size: 0.76rem;
    font-weight: 600;
    color: var(--cui-text-primary);
    word-break: break-word;
  }

  .ev-specs {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 12px;
  }

  .ev-specs div {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .ev-specs dt {
    font-size: 0.64rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-tertiary);
  }

  .ev-specs dd {
    margin: 0;
    font-size: 0.74rem;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ev-score {
    color: var(--cui-text-secondary);
    font-size: 0.68rem;
  }

  .ev-decision-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .ev-choice {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 36px;
    padding: 0 12px;
    font-size: 0.78rem;
    font-weight: 600;
    border: 1px solid var(--cui-line-strong);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      border-color 140ms ease,
      color 140ms ease,
      background 140ms ease;
  }

  .ev-choice:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .ev-choice--overwrite.active {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    color: var(--cui-primary);
  }

  .ev-choice--skip.active {
    border-color: var(--cui-warning);
    background: color-mix(in srgb, var(--cui-warning) 12%, var(--cui-surface-2));
    color: var(--cui-warning);
  }

  .ev-rec-tag {
    font: 700 0.6rem / 1 var(--cui-font-mono);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    padding: 2px 5px;
    border: 1px solid currentColor;
    opacity: 0.85;
  }

  .ev-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
  }

  .ev-footer-left,
  .ev-footer-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  @media (max-width: 720px) {
    .ev-compare-grid {
      grid-template-columns: 1fr;
    }

    .ev-compare-arrow {
      transform: rotate(90deg);
    }

    .ev-decision-row {
      grid-template-columns: 1fr;
    }

    .ev-profile-pill {
      align-items: flex-start;
    }
  }
</style>
