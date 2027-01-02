<script lang="ts">
  import { BookOpen, ExternalLink, Layers, Loader2, RefreshCw, Sparkles } from 'lucide-svelte';
  import { Button } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import TitleBibleStatusPill from '$lib/components/dubbing/TitleBibleStatusPill.svelte';
  import {
    evolveDubbingTitle,
    formatDubbingApiError,
    generateDubbingSubtitles,
    type DubbingTitleBible,
    type TitleSubtitleArchiveItem,
  } from '$lib/api/dubbing';
  import { toasts } from '$lib/stores/toasts';

  export interface MissingSeasonEpisodeTarget {
    fileId?: number | null;
    canonicalPath?: string | null;
    season?: number | null;
    episode?: number | null;
    label?: string;
  }

  interface Props {
    title: string;
    scopeKey: string | null;
    tmdbId?: number | null;
    fileId?: number | null;
    canonicalPath?: string | null;
    season?: number | null;
    episode?: number | null;
    bible?: DubbingTitleBible | Record<string, unknown> | null;
    subtitles?: TitleSubtitleArchiveItem[];
    bibleLoading?: boolean;
    seasonMissingEpisodes?: MissingSeasonEpisodeTarget[];
    onEvolved?: () => void;
    onJobQueued?: (jobIds: string[]) => void;
    onOpenJob?: (jobId: string) => void;
  }

  let {
    title,
    scopeKey,
    tmdbId = null,
    fileId = null,
    canonicalPath = null,
    season = null,
    episode = null,
    bible = null,
    subtitles = [],
    bibleLoading = false,
    seasonMissingEpisodes = [],
    onEvolved,
    onJobQueued,
    onOpenJob,
  }: Props = $props();

  const MODE_OPTIONS = [
    { value: 'auto', label: 'Auto (Recommended)', sub: 'Whisper ASR + Hardsub OCR fallback' },
    { value: 'whisper', label: 'Whisper ASR', sub: 'Audio speech-to-text' },
    { value: 'hardsub_ocr', label: 'Hardsub OCR', sub: 'Extract burned-in subtitles' },
  ];

  let scopeMode = $state<'single' | 'season'>('single');
  let genMode = $state<'auto' | 'whisper' | 'hardsub_ocr'>('auto');
  let evolving = $state(false);
  let submitting = $state(false);
  let queuedJobIds = $state<string[]>([]);
  let errorMsg = $state<string | null>(null);

  const glossaryCount = $derived(
    bible && typeof (bible as DubbingTitleBible).glossary === 'object' && (bible as DubbingTitleBible).glossary
      ? Object.keys((bible as DubbingTitleBible).glossary ?? {}).length
      : 0,
  );
  const honorificsCount = $derived(
    bible &&
      typeof (bible as DubbingTitleBible).honorific_pairs === 'object' &&
      (bible as DubbingTitleBible).honorific_pairs
      ? Object.keys((bible as DubbingTitleBible).honorific_pairs ?? {}).length
      : 0,
  );
  const viSubs = $derived(
    subtitles.filter((item) => String(item.lang ?? '').toLowerCase() === 'vi'),
  );
  const minedCount = $derived(viSubs.filter((item) => Boolean(item.mined_into_bible)).length);
  const unminedCount = $derived(Math.max(0, viSubs.length - minedCount));

  const validSeasonMissing = $derived(
    seasonMissingEpisodes.filter((ep) => Boolean(ep.canonicalPath || (ep.fileId && ep.fileId > 0))),
  );
  const canGenerateSingle = $derived(Boolean(canonicalPath || (fileId && fileId > 0)));
  const canSubmit = $derived(
    scopeMode === 'season' ? validSeasonMissing.length > 0 : canGenerateSingle,
  );

  async function handleEvolveFirst() {
    if (!scopeKey || evolving) return;
    evolving = true;
    errorMsg = null;
    try {
      await evolveDubbingTitle(scopeKey, {
        use_flasharr: true,
        include_approved_generated: true,
      });
      toasts.success('Series Bible updated from existing VI episodes.');
      onEvolved?.();
    } catch (err) {
      errorMsg = formatDubbingApiError(err, 'Could not evolve Series Bible.');
      toasts.error(errorMsg);
    } finally {
      evolving = false;
    }
  }

  async function handleGenerate() {
    if (!canSubmit || submitting) return;
    submitting = true;
    errorMsg = null;
    queuedJobIds = [];

    try {
      const targets: MissingSeasonEpisodeTarget[] =
        scopeMode === 'season'
          ? validSeasonMissing
          : [
              {
                fileId,
                canonicalPath,
                season,
                episode,
              },
            ];

      // Decision #4: When queueing multiple missing episodes in a Season,
      // Evolve Bible once first if unmined VI subs exist, then queue sub jobs.
      if (scopeMode === 'season' && scopeKey && unminedCount > 0) {
        try {
          await evolveDubbingTitle(scopeKey, {
            use_flasharr: true,
            include_approved_generated: true,
          });
          onEvolved?.();
        } catch {
          // Non-fatal: Gate 0 inside Dubarr will still handle evolution.
        }
      }

      const ids: string[] = [];
      for (const target of targets) {
        const res = await generateDubbingSubtitles({
          canonical_path: target.canonicalPath || undefined,
          library_file_id: target.fileId && target.fileId > 0 ? target.fileId : undefined,
          target_lang: 'vi',
          mode: genMode,
          title,
          tmdb_id: tmdbId && tmdbId > 0 ? tmdbId : undefined,
          season: target.season ?? undefined,
          episode: target.episode ?? undefined,
        });
        const jid = String(res.job_id ?? res.id ?? '').trim();
        if (jid) ids.push(jid);
      }

      queuedJobIds = ids;
      toasts.success(
        targets.length > 1
          ? `Queued ${targets.length} VI subtitle generation jobs on Dubarr.`
          : 'Queued VI subtitle generation job on Dubarr.',
      );
      onJobQueued?.(ids);
    } catch (err) {
      errorMsg = formatDubbingApiError(err, 'Could not submit VI subtitle generation request to Dubarr.');
      toasts.error(errorMsg);
    } finally {
      submitting = false;
    }
  }
</script>

<div class="ai-gen-tab" data-testid="subtitle-ai-generate-tab">
  <!-- Bible Readiness Card -->
  <section class="readiness-card">
    <div class="readiness-head">
      <div class="readiness-title">
        <BookOpen size={16} aria-hidden="true" />
        <h3>Bible Readiness</h3>
      </div>
      <TitleBibleStatusPill
        {scopeKey}
        {bible}
        {subtitles}
        loading={bibleLoading}
        {evolving}
        compact
        onEvolve={scopeKey ? handleEvolveFirst : undefined}
      />
    </div>

    <div class="readiness-metrics">
      <div class="metric">
        <span class="metric-label">VI episodes learned</span>
        <strong class="mono">{minedCount}/{viSubs.length}</strong>
      </div>
      <div class="metric">
        <span class="metric-label">Glossary</span>
        <strong class="mono">{glossaryCount}</strong>
      </div>
      <div class="metric">
        <span class="metric-label">Honorifics</span>
        <strong class="mono">{honorificsCount}</strong>
      </div>
    </div>

    {#if scopeKey && unminedCount > 0}
      <div class="evolve-hint">
        <span>{unminedCount} unmined VI subtitle(s) ready to sync into Bible.</span>
        <Button
          variant="ghost"
          size="sm"
          loading={evolving}
          onclick={handleEvolveFirst}
        >
          <RefreshCw size={13} aria-hidden="true" /> Evolve Bible first
        </Button>
      </div>
    {/if}
  </section>

  <!-- Scope & Options -->
  <section class="gen-config">
    <div class="field-group">
      <span class="field-label">VI subtitle generation scope</span>
      <div class="scope-toggle" role="radiogroup" aria-label="VI subtitle generation scope">
        <button
          type="button"
          role="radio"
          class="scope-option"
          class:active={scopeMode === 'single'}
          aria-checked={scopeMode === 'single'}
          onclick={() => (scopeMode = 'single')}
          data-testid="ai-scope-single"
        >
          <strong>This episode only</strong>
          <span>
            {season != null && episode != null
              ? `S${String(season).padStart(2, '0')}E${String(episode).padStart(2, '0')}`
              : 'Current file'}
          </span>
        </button>

        <button
          type="button"
          role="radio"
          class="scope-option"
          class:active={scopeMode === 'season'}
          aria-checked={scopeMode === 'season'}
          disabled={validSeasonMissing.length === 0}
          onclick={() => (scopeMode = 'season')}
          data-testid="ai-scope-season"
        >
          <strong>
            <Layers size={13} aria-hidden="true" />
            All {validSeasonMissing.length} missing VI in Season
          </strong>
          <span>Evolve Bible once then queue subtitle jobs</span>
        </button>
      </div>
    </div>

    <div class="config-row">
      <div class="field-group flex-1">
        <span class="field-label">Recognition Mode</span>
        <LucianSelect
          ariaLabel="AI subtitle generation mode"
          options={MODE_OPTIONS}
          value={genMode}
          onchange={(next) => (genMode = next as 'auto' | 'whisper' | 'hardsub_ocr')}
        />
      </div>

      <div class="field-group lang-box">
        <span class="field-label">Target Language</span>
        <div class="lang-readonly mono">VI · Vietnamese</div>
      </div>
    </div>

    {#if errorMsg}
      <div class="gen-error" role="alert">{errorMsg}</div>
    {/if}

    {#if !canSubmit}
      <div class="gen-note">
        Imported video file on disk (canonical path or library file ID) is required to generate subtitles via Dubarr.
      </div>
    {/if}

    <div class="gen-actions">
      <Button
        variant="primary"
        size="sm"
        loading={submitting}
        disabled={!canSubmit}
        onclick={handleGenerate}
      >
        {#if submitting}
          <Loader2 size={15} class="spin" aria-hidden="true" />
        {:else}
          <Sparkles size={15} aria-hidden="true" />
        {/if}
        Generate VI Sub via Dubarr
      </Button>

      {#if queuedJobIds.length > 0}
        {#if onOpenJob}
          <Button variant="ghost" size="sm" onclick={() => onOpenJob?.(queuedJobIds[0])}>
            <ExternalLink size={14} aria-hidden="true" /> Track Progress ({queuedJobIds[0]})
          </Button>
        {:else}
          <a class="cui-button" data-variant="ghost" href="/dubbing">
            <ExternalLink size={14} aria-hidden="true" /> Track on Dubbing Queue
          </a>
        {/if}
      {/if}
    </div>
  </section>
</div>

<style>
  .ai-gen-tab {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .readiness-card,
  .gen-config {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
  }

  .readiness-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }

  .readiness-title {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--cui-primary);
  }

  .readiness-title h3 {
    margin: 0;
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .readiness-metrics {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  .metric {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }

  .metric-label {
    font-size: 11px;
    color: var(--cui-text-tertiary);
  }

  .metric strong {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .evolve-hint {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-1));
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }

  .scope-toggle {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  @media (max-width: 640px) {
    .scope-toggle {
      grid-template-columns: 1fr;
    }
  }

  .scope-option {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 10px 12px;
    text-align: left;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    color: var(--cui-text-primary);
    cursor: pointer;
  }

  .scope-option strong {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--cui-text-xs);
  }

  .scope-option span {
    font-size: 11px;
    color: var(--cui-text-tertiary);
  }

  .scope-option.active {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-1));
  }

  .scope-option:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .config-row {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    flex-wrap: wrap;
  }

  .flex-1 {
    flex: 1;
    min-width: 220px;
  }

  .lang-box {
    min-width: 150px;
  }

  .lang-readonly {
    display: flex;
    align-items: center;
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    font-size: var(--cui-text-xs);
    color: var(--cui-primary);
    font-weight: 600;
  }

  .gen-error {
    padding: 8px 10px;
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }

  .gen-note {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .gen-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }
</style>
