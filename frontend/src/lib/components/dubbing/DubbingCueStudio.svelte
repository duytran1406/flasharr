<script lang="ts">
  import { onDestroy } from 'svelte';
  import {
    AudioWaveform,
    Lock,
    Music,
    Pause,
    Play,
    RefreshCw,
    Save,
    Sparkles,
    Unlock,
    Volume2,
  } from 'lucide-svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import {
    cueDubAudioUrl,
    cueOriginalAudioUrl,
    fetchJobCues,
    formatDubbingApiError,
    isActionableReviewCue,
    patchJobCues,
    remixJob,
    resynthCue,
    type DubbingBatchRecord,
    type DubbingCueItem,
  } from '$lib/api/dubbing';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import LucianPillTabs from './lucian/LucianPillTabs.svelte';
  import { authStore } from '$lib/stores/auth.svelte';
  import { toasts } from '$lib/stores/toasts';
  import {
    buildDubbingQueueRows,
    formatMsRange,
    type NormalizedQueueJob,
  } from './dubbingManagementHelpers';
  import {
    formatSingingLockText,
    isCueSingingLocked,
    stripSingingSymbols,
  } from './dubbingReviewHelpers';

  interface Props {
    batches: DubbingBatchRecord[];
    initialJobId?: string | null;
    onChanged?: () => void;
  }

  type WaveSurferInstance = {
    load: (url: string) => Promise<void> | void;
    play: () => Promise<void> | void;
    pause: () => void;
    destroy: () => void;
    isPlaying: () => boolean;
    getCurrentTime: () => number;
    getDuration: () => number;
    setTime: (time: number) => void;
    on: (event: string, cb: (...args: unknown[]) => void) => void;
  };

  let { batches, initialJobId = null, onChanged }: Props = $props();

  const readOnly = $derived(authStore.isViewer);

  const availableJobs = $derived.by(() => {
    const view = buildDubbingQueueRows(batches, 'all', '');
    const jobs: NormalizedQueueJob[] = [];
    for (const row of view.rows) {
      if (row.kind === 'single') jobs.push(row.job);
      else jobs.push(...row.jobs);
    }
    return jobs.filter((j) => Boolean(j.jobId));
  });

  const jobOptions = $derived(
    availableJobs.map((j) => ({
      value: j.jobId,
      label: j.label || j.jobId,
    })),
  );

  let selectedJobId = $state<string>('');
  let loading = $state(false);
  let error = $state('');
  let cues = $state<DubbingCueItem[]>([]);
  let filterTab = $state<'exceptions' | 'all'>('all');
  let activeCueId = $state<number | null>(null);

  let draftCharacter = $state<Record<number, string>>({});
  let draftText = $state<Record<number, string>>({});
  let previousCharacter = $state<Record<number, string>>({});
  let busyCueId = $state<number | null>(null);
  let remixing = $state(false);
  let audioBust = $state<Record<number, number>>({});

  // WaveSurfer synchronized dual-track state
  let origWaveEl = $state<HTMLDivElement | null>(null);
  let dubWaveEl = $state<HTMLDivElement | null>(null);
  let origWs: WaveSurferInstance | null = null;
  let dubWs: WaveSurferInstance | null = null;
  let origPlaying = $state(false);
  let dubPlaying = $state(false);
  let origFallbackReason = $state<string | null>(null);
  let dubFallbackReason = $state<string | null>(null);
  let syncPlayhead = $state(true);
  let syncGuard = false;

  const exceptionCues = $derived(cues.filter((c) => isActionableReviewCue(c)));
  const visibleCues = $derived(filterTab === 'exceptions' ? exceptionCues : cues);
  const activeCue = $derived(
    visibleCues.find((c) => c.cue_id === activeCueId) ?? visibleCues[0] ?? null,
  );

  const filterTabItems = $derived([
    { id: 'all', label: `All (${cues.length})` },
    { id: 'exceptions', label: `Exceptions (${exceptionCues.length})` },
  ]);

  function cueCharacterValue(cue: DubbingCueItem): string {
    if (typeof cue.character_name === 'string' && cue.character_name.trim()) {
      return cue.character_name.trim();
    }
    const over = cue.user_override;
    if (over && typeof over === 'object' && typeof over.character_name === 'string') {
      return over.character_name;
    }
    const mach = cue.machine_assignment;
    if (mach && typeof mach === 'object' && typeof mach.character_name === 'string') {
      return mach.character_name;
    }
    return '';
  }

  function cueTextValue(cue: DubbingCueItem): string {
    if (typeof cue.translated_text === 'string') return cue.translated_text;
    if (typeof cue.text === 'string') return cue.text;
    return '';
  }

  function isCueLocked(cue: DubbingCueItem): boolean {
    return isCueSingingLocked({
      playbackPolicy: cue.playback_policy,
      characterName: draftCharacter[cue.cue_id] ?? cueCharacterValue(cue),
      text: draftText[cue.cue_id] ?? cueTextValue(cue),
    });
  }

  function initDrafts(list: DubbingCueItem[]) {
    const nextChar: Record<number, string> = {};
    const nextText: Record<number, string> = {};
    for (const c of list) {
      nextChar[c.cue_id] = cueCharacterValue(c);
      nextText[c.cue_id] = cueTextValue(c);
    }
    draftCharacter = nextChar;
    draftText = nextText;
  }

  async function loadCues(targetJobId: string) {
    if (!targetJobId) {
      cues = [];
      activeCueId = null;
      return;
    }
    loading = true;
    error = '';
    try {
      const res = await fetchJobCues(targetJobId);
      const raw = Array.isArray(res.cues) ? res.cues : Array.isArray(res.items) ? res.items : [];
      const list = raw.filter((item): item is DubbingCueItem =>
        Boolean(item && typeof item === 'object' && 'cue_id' in item),
      );
      cues = list;
      initDrafts(list);
      if (list.length > 0 && !list.some((c) => c.cue_id === activeCueId)) {
        activeCueId = list[0].cue_id;
      } else if (list.length === 0) {
        activeCueId = null;
      }
    } catch (err) {
      error = formatDubbingApiError(err, 'Failed to load cues for this episode.');
      cues = [];
      activeCueId = null;
    } finally {
      loading = false;
    }
  }

  function destroyWaveforms() {
    origPlaying = false;
    dubPlaying = false;
    try {
      origWs?.destroy();
    } catch {
      // ignore teardown errors
    }
    try {
      dubWs?.destroy();
    } catch {
      // ignore teardown errors
    }
    origWs = null;
    dubWs = null;
  }

  function safeUrl(kind: 'original' | 'dub', cueId: number | null): string | null {
    if (!selectedJobId || cueId == null) return null;
    try {
      const bust = audioBust[cueId];
      const u =
        kind === 'original'
          ? cueOriginalAudioUrl(selectedJobId, cueId, bust)
          : cueDubAudioUrl(selectedJobId, cueId, bust);
      return u && u.trim() ? u : null;
    } catch {
      return null;
    }
  }

  async function initWaveforms(cueId: number | null) {
    destroyWaveforms();
    origFallbackReason = null;
    dubFallbackReason = null;

    if (cueId == null || !selectedJobId) return;

    const origUrl = safeUrl('original', cueId);
    const dubUrl = safeUrl('dub', cueId);

    if (!origUrl) origFallbackReason = 'No original audio URL';
    if (!dubUrl) dubFallbackReason = 'No dub audio URL';

    const canUseWaveSurfer =
      typeof window !== 'undefined' &&
      typeof document !== 'undefined' &&
      (typeof AudioContext !== 'undefined' ||
        typeof (window as unknown as { webkitAudioContext?: unknown }).webkitAudioContext !==
          'undefined');

    if (!canUseWaveSurfer) {
      if (origUrl) origFallbackReason = 'Waveform preview unavailable in this environment';
      if (dubUrl) dubFallbackReason = 'Waveform preview unavailable in this environment';
      return;
    }

    try {
      const mod = await import('wavesurfer.js');
      const WaveSurfer = mod.default;

      if (origWaveEl && origUrl) {
        try {
          origWs = WaveSurfer.create({
            container: origWaveEl,
            waveColor: 'rgba(148, 163, 184, 0.45)',
            progressColor: 'rgba(148, 163, 184, 0.95)',
            cursorColor: '#e2e8f0',
            barWidth: 2,
            barGap: 2,
            barRadius: 2,
            height: 54,
            normalize: true,
          }) as unknown as WaveSurferInstance;

          origWs.on('play', () => {
            origPlaying = true;
            if (syncPlayhead && dubWs?.isPlaying()) dubWs.pause();
          });
          origWs.on('pause', () => (origPlaying = false));
          origWs.on('finish', () => (origPlaying = false));
          origWs.on('error', () => {
            origFallbackReason = 'Original audio unavailable';
          });
          origWs.on('interaction', () => {
            if (!syncPlayhead || syncGuard || !origWs || !dubWs) return;
            syncGuard = true;
            const ratio =
              origWs.getDuration() > 0 ? origWs.getCurrentTime() / origWs.getDuration() : 0;
            if (dubWs.getDuration() > 0) dubWs.setTime(ratio * dubWs.getDuration());
            syncGuard = false;
          });
          void Promise.resolve(origWs.load(origUrl)).catch(() => {
            origFallbackReason = 'Original audio could not be decoded';
          });
        } catch {
          origFallbackReason = 'Original waveform failed to initialize';
        }
      }

      if (dubWaveEl && dubUrl) {
        try {
          dubWs = WaveSurfer.create({
            container: dubWaveEl,
            waveColor: 'rgba(56, 189, 248, 0.35)',
            progressColor: '#38bdf8',
            cursorColor: '#7dd3fc',
            barWidth: 2,
            barGap: 2,
            barRadius: 2,
            height: 54,
            normalize: true,
          }) as unknown as WaveSurferInstance;

          dubWs.on('play', () => {
            dubPlaying = true;
            if (syncPlayhead && origWs?.isPlaying()) origWs.pause();
          });
          dubWs.on('pause', () => (dubPlaying = false));
          dubWs.on('finish', () => (dubPlaying = false));
          dubWs.on('error', () => {
            dubFallbackReason = 'Dub audio unavailable';
          });
          dubWs.on('interaction', () => {
            if (!syncPlayhead || syncGuard || !origWs || !dubWs) return;
            syncGuard = true;
            const ratio =
              dubWs.getDuration() > 0 ? dubWs.getCurrentTime() / dubWs.getDuration() : 0;
            if (origWs.getDuration() > 0) origWs.setTime(ratio * origWs.getDuration());
            syncGuard = false;
          });
          void Promise.resolve(dubWs.load(dubUrl)).catch(() => {
            dubFallbackReason = 'Dub audio could not be decoded';
          });
        } catch {
          dubFallbackReason = 'Dub waveform failed to initialize';
        }
      }
    } catch {
      if (origUrl) origFallbackReason = 'Waveform module unavailable';
      if (dubUrl) dubFallbackReason = 'Waveform module unavailable';
    }
  }

  function togglePlay(kind: 'original' | 'dub') {
    const target = kind === 'original' ? origWs : dubWs;
    if (!target) {
      toasts.warning(`No playable ${kind} waveform for this cue.`);
      return;
    }
    if (target.isPlaying()) target.pause();
    else void Promise.resolve(target.play()).catch(() => {});
  }

  async function saveAndResynth(cue: DubbingCueItem, shouldResynth: boolean) {
    if (readOnly || !selectedJobId) return;
    if (shouldResynth && isCueLocked(cue)) {
      toasts.warning('Unlock singing cue before paying to re-synthesize.');
      return;
    }
    busyCueId = cue.cue_id;
    const charName = (draftCharacter[cue.cue_id] ?? '').trim() || null;
    const translated = (draftText[cue.cue_id] ?? '').trim();
    try {
      await patchJobCues(selectedJobId, {
        cue_id: cue.cue_id,
        character_name: charName,
        translated_text: translated,
        verified_by: 'user',
      });
      if (shouldResynth) {
        await resynthCue(selectedJobId, cue.cue_id, {
          character_name: charName,
          voice_id: null,
          text: translated || null,
          dry_run: null,
          remix_and_publish: false,
        });
        audioBust = { ...audioBust, [cue.cue_id]: Date.now() };
        toasts.success(`Cue #${cue.cue_id} saved and re-synthesized.`);
      } else {
        toasts.success(`Cue #${cue.cue_id} saved.`);
      }
      await loadCues(selectedJobId);
      onChanged?.();
    } catch (err) {
      toasts.error(formatDubbingApiError(err, `Failed to update cue #${cue.cue_id}.`));
    } finally {
      busyCueId = null;
    }
  }

  async function toggleSingingLock(cue: DubbingCueItem) {
    if (readOnly || !selectedJobId) return;
    const currentlyLocked = isCueLocked(cue);
    busyCueId = cue.cue_id;
    try {
      if (!currentlyLocked) {
        const curChar = (draftCharacter[cue.cue_id] ?? '').trim();
        if (curChar && curChar.toUpperCase() !== 'SINGING') {
          previousCharacter = { ...previousCharacter, [cue.cue_id]: curChar };
        }
        const lockedText = formatSingingLockText(draftText[cue.cue_id] ?? cueTextValue(cue));
        draftCharacter = { ...draftCharacter, [cue.cue_id]: 'SINGING' };
        draftText = { ...draftText, [cue.cue_id]: lockedText };
        await patchJobCues(selectedJobId, {
          cue_id: cue.cue_id,
          character_name: 'SINGING',
          translated_text: lockedText,
          verified_by: 'user',
        });
        toasts.success(`Cue #${cue.cue_id} locked as ♪ Keep Original (0 cr).`);
      } else {
        const cleanText = stripSingingSymbols(draftText[cue.cue_id] ?? cueTextValue(cue));
        const restoredChar = previousCharacter[cue.cue_id] ?? '';
        const curChar = (draftCharacter[cue.cue_id] ?? '').trim();
        const nextChar = curChar.toUpperCase() === 'SINGING' ? restoredChar : curChar;
        draftCharacter = { ...draftCharacter, [cue.cue_id]: nextChar };
        draftText = { ...draftText, [cue.cue_id]: cleanText };
        await patchJobCues(selectedJobId, {
          cue_id: cue.cue_id,
          character_name: nextChar || null,
          translated_text: cleanText,
          verified_by: 'user',
        });
        toasts.success(`Cue #${cue.cue_id} unlocked for dubbing.`);
      }
      await loadCues(selectedJobId);
      onChanged?.();
    } catch (err) {
      toasts.error(formatDubbingApiError(err, `Failed to toggle lock on cue #${cue.cue_id}.`));
    } finally {
      busyCueId = null;
    }
  }

  async function handleHotRemix() {
    if (readOnly || !selectedJobId) return;
    remixing = true;
    try {
      await remixJob(selectedJobId, {});
      toasts.success('Hot Remix & republish triggered.');
      onChanged?.();
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Failed to trigger Hot Remix.'));
    } finally {
      remixing = false;
    }
  }

  $effect(() => {
    if (initialJobId && initialJobId !== selectedJobId) {
      selectedJobId = initialJobId;
    } else if (!selectedJobId && availableJobs.length > 0) {
      selectedJobId = availableJobs[0].jobId;
    }
  });

  $effect(() => {
    if (selectedJobId) {
      void loadCues(selectedJobId);
    }
  });

  $effect(() => {
    const id = activeCue?.cue_id ?? null;
    const _bust = id != null ? audioBust[id] : 0;
    void _bust;
    void initWaveforms(id);
  });

  onDestroy(() => {
    destroyWaveforms();
  });
</script>

<section class="dcs-root" aria-label="Cue Studio">
  <header class="dcs-toolbar">
    <div class="dcs-title-group">
      <span class="dcs-icon" aria-hidden="true">
        <AudioWaveform size={16} />
      </span>
      <div>
        <h2>Cue Studio</h2>
        <p>Synchronized Original vs Dub waveforms with 1-click per-cue resynth</p>
      </div>
    </div>

    <div class="dcs-toolbar-controls">
      <div class="dcs-job-picker">
        <LucianSelect
          ariaLabel="Select episode for Cue Studio"
          compact
          options={jobOptions}
          value={selectedJobId}
          onchange={(v) => {
            selectedJobId = v;
            activeCueId = null;
          }}
        />
      </div>

      {#if !readOnly && selectedJobId}
        <Button variant="secondary" size="sm" loading={remixing} onclick={handleHotRemix}>
          <RefreshCw size={14} aria-hidden="true" /> Hot Remix
        </Button>
      {/if}

      {#if selectedJobId}
        <Button variant="ghost" size="sm" {loading} onclick={() => void loadCues(selectedJobId)}>
          <RefreshCw size={14} aria-hidden="true" /> Reload
        </Button>
      {/if}
    </div>
  </header>

  <div class="dcs-grid">
    <!-- Column 1: Cue List -->
    <aside class="dcs-list-col" aria-label="Episode cue list">
      <div class="dcs-list-head">
        <LucianPillTabs
          ariaLabel="Filter cues"
          tabs={filterTabItems}
          active={filterTab}
          onchange={(v) => (filterTab = v === 'exceptions' ? 'exceptions' : 'all')}
        />
      </div>

      {#if loading && cues.length === 0}
        <p class="dcs-muted">Loading cues…</p>
      {:else if error}
        <p class="dcs-error" role="alert">{error}</p>
      {:else if visibleCues.length === 0}
        <p class="dcs-muted">
          {selectedJobId
            ? filterTab === 'exceptions'
              ? 'No exception cues for this episode.'
              : 'No cues available yet for this episode.'
            : 'Select an episode above to inspect its cues.'}
        </p>
      {:else}
        <ul class="dcs-cue-list" role="listbox" aria-label="Cues">
          {#each visibleCues as cue (cue.cue_id)}
            {@const isSelected = activeCue?.cue_id === cue.cue_id}
            {@const flagged = isActionableReviewCue(cue)}
            {@const locked = isCueLocked(cue)}
            {@const isBusy = busyCueId === cue.cue_id}
            <li>
              <div
                class="dcs-cue-row"
                class:is-selected={isSelected}
                class:is-flagged={flagged}
                role="option"
                aria-selected={isSelected}
                tabindex="0"
                onclick={() => (activeCueId = cue.cue_id)}
                onkeydown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    activeCueId = cue.cue_id;
                  }
                }}
              >
                <div class="dcs-cue-row-top">
                  <span class="mono dcs-cue-id">#{cue.cue_id}</span>
                  <span class="mono dcs-cue-time">{formatMsRange(cue.start_ms, cue.end_ms)}</span>
                  <Badge tone={flagged ? 'warning' : 'neutral'} size="xs" mono>
                    {cue.speaker_cluster || 'UNK'}
                  </Badge>
                  {#if locked}
                    <Music size={11} class="dcs-lock-ico" aria-label="Singing locked" />
                  {/if}
                  {#if !readOnly && !locked}
                    <button
                      type="button"
                      class="dcs-quick-resynth"
                      aria-label={`1-click resynth cue #${cue.cue_id}`}
                      title="1-click resynth"
                      disabled={isBusy}
                      onclick={(e) => {
                        e.stopPropagation();
                        activeCueId = cue.cue_id;
                        void saveAndResynth(cue, true);
                      }}
                    >
                      <Sparkles size={12} aria-hidden="true" />
                    </button>
                  {/if}
                </div>
                <p class="dcs-cue-snippet">
                  {(draftText[cue.cue_id] ?? cueTextValue(cue)) || cue.source_text || '—'}
                </p>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </aside>

    <!-- Column 2: Synchronized Waveform & Editor -->
    <div class="dcs-editor-col">
      {#if !activeCue}
        <div class="dcs-empty">
          <Volume2 size={28} aria-hidden="true" />
          <strong>Select a cue to compare waveforms</strong>
          <p>Original and dubbed audio stay playhead-synced for instant A/B listening.</p>
        </div>
      {:else}
        {@const locked = isCueLocked(activeCue)}
        {@const isBusy = busyCueId === activeCue.cue_id}
        <div class="dcs-editor-head">
          <div class="dcs-editor-meta">
            <span class="mono dcs-active-id">Cue #{activeCue.cue_id}</span>
            <span class="mono dcs-active-range"
              >{formatMsRange(activeCue.start_ms, activeCue.end_ms)}</span
            >
            <Badge tone={isActionableReviewCue(activeCue) ? 'warning' : 'info'} size="xs" mono>
              {activeCue.speaker_cluster || 'UNKNOWN'}
            </Badge>
            {#if locked}
              <Badge tone="success" size="xs">♪ Keep Original (0 cr)</Badge>
            {/if}
          </div>

          <button
            type="button"
            class="dcs-sync-toggle"
            class:is-on={syncPlayhead}
            aria-pressed={syncPlayhead}
            onclick={() => (syncPlayhead = !syncPlayhead)}
          >
            Sync A/B: {syncPlayhead ? 'ON' : 'OFF'}
          </button>
        </div>

        <!-- Dual Synchronized Waveforms -->
        <div class="dcs-wave-stack" aria-label="Synchronized Original and Dub waveforms">
          <div class="dcs-wave-card">
            <div class="dcs-wave-head">
              <span class="dcs-track-badge is-orig">ORIGINAL</span>
              <Button variant="ghost" size="sm" onclick={() => togglePlay('original')}>
                {#if origPlaying}
                  <Pause size={13} aria-hidden="true" /> Pause
                {:else}
                  <Play size={13} aria-hidden="true" /> Play
                {/if}
              </Button>
            </div>
            {#if origFallbackReason}
              <div class="dcs-wave-fallback" role="status">
                <span class="dcs-fallback-bars" aria-hidden="true"></span>
                <small>{origFallbackReason}</small>
              </div>
            {:else}
              <div class="dcs-wave-host" bind:this={origWaveEl}></div>
            {/if}
          </div>

          <div class="dcs-wave-card">
            <div class="dcs-wave-head">
              <span class="dcs-track-badge is-dub">DUB (VI)</span>
              <Button variant="secondary" size="sm" onclick={() => togglePlay('dub')}>
                {#if dubPlaying}
                  <Pause size={13} aria-hidden="true" /> Pause
                {:else}
                  <Play size={13} aria-hidden="true" /> Play
                {/if}
              </Button>
            </div>
            {#if dubFallbackReason}
              <div class="dcs-wave-fallback is-dub" role="status">
                <span class="dcs-fallback-bars" aria-hidden="true"></span>
                <small>{dubFallbackReason}</small>
              </div>
            {:else}
              <div class="dcs-wave-host" bind:this={dubWaveEl}></div>
            {/if}
          </div>
        </div>

        {#if activeCue.source_text}
          <div class="dcs-source-box">
            <small>Source line</small>
            <p>{activeCue.source_text}</p>
          </div>
        {/if}

        <div class="dcs-form">
          <label class="dcs-field">
            <span>Character override</span>
            <input
              type="text"
              class="inset-input"
              placeholder="e.g. NARRATOR, SOLA, SINGING"
              readonly={readOnly}
              value={draftCharacter[activeCue.cue_id] ?? ''}
              oninput={(e) => {
                if (readOnly) return;
                draftCharacter = {
                  ...draftCharacter,
                  [activeCue.cue_id]: (e.currentTarget as HTMLInputElement).value,
                };
              }}
            />
          </label>

          <label class="dcs-field">
            <span>Translated dub text</span>
            <textarea
              class="inset-input dcs-textarea"
              rows="3"
              readonly={readOnly}
              value={draftText[activeCue.cue_id] ?? ''}
              oninput={(e) => {
                if (readOnly) return;
                draftText = {
                  ...draftText,
                  [activeCue.cue_id]: (e.currentTarget as HTMLTextAreaElement).value,
                };
              }}></textarea>
          </label>
        </div>

        {#if !readOnly}
          <div class="dcs-actions">
            <Button
              variant="ghost"
              size="sm"
              loading={isBusy}
              onclick={() => void toggleSingingLock(activeCue)}
            >
              {#if locked}
                <Unlock size={14} aria-hidden="true" /> Unlock for Dub
              {:else}
                <Lock size={14} aria-hidden="true" /> Lock ♪ Keep Original
              {/if}
            </Button>

            <div class="dcs-actions-right">
              <Button
                variant="secondary"
                size="sm"
                loading={isBusy}
                onclick={() => void saveAndResynth(activeCue, false)}
              >
                <Save size={14} aria-hidden="true" /> Save Text
              </Button>
              <Button
                variant="primary"
                size="sm"
                disabled={locked}
                loading={isBusy}
                onclick={() => void saveAndResynth(activeCue, true)}
              >
                <Sparkles size={14} aria-hidden="true" /> Save & 1-Click Resynth
              </Button>
            </div>
          </div>
        {/if}
      {/if}
    </div>
  </div>
</section>

<style>
  .dcs-root {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px;
    background: color-mix(in srgb, var(--cui-surface-2) 86%, var(--cui-surface-1, #0a0c12));
    border: 1px solid var(--cui-line-strong);
    clip-path: var(--cui-chamfer-lg);
  }

  .dcs-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px 14px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--cui-line);
  }

  .dcs-title-group {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .dcs-icon {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    background: var(--cui-tone-primary-bg);
    border: 1px solid var(--cui-tone-primary-border);
    color: var(--cui-primary);
    clip-path: var(--cui-chamfer-xs);
  }

  .dcs-title-group h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 0.95rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .dcs-title-group p {
    margin: 1px 0 0;
    font-size: 0.72rem;
    color: var(--cui-text-tertiary);
  }

  .dcs-toolbar-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .dcs-job-picker {
    min-width: 210px;
  }

  .dcs-grid {
    display: grid;
    grid-template-columns: minmax(280px, 360px) minmax(0, 1fr);
    gap: 14px;
    min-height: 460px;
  }

  .dcs-list-col {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    padding: 10px;
    background: color-mix(in srgb, var(--cui-surface-1, #090b10) 88%, transparent);
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-md);
  }

  .dcs-list-head {
    flex: none;
  }

  .dcs-cue-list {
    flex: 1;
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-y: auto;
    max-height: 520px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .dcs-cue-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 10px;
    border: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-2) 70%, transparent);
    cursor: pointer;
    clip-path: var(--cui-chamfer-xs);
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease;
  }

  .dcs-cue-row:hover {
    background: var(--cui-surface-3);
  }

  .dcs-cue-row.is-flagged {
    border-color: color-mix(in srgb, var(--cui-warning) 45%, transparent);
  }

  .dcs-cue-row.is-selected {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--cui-primary) 30%, transparent);
  }

  .dcs-cue-row-top {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .dcs-cue-id {
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .dcs-cue-time {
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    margin-right: auto;
  }

  .dcs-quick-resynth {
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border: 1px solid var(--cui-tone-primary-border);
    background: var(--cui-tone-primary-bg);
    color: var(--cui-primary);
    cursor: pointer;
    clip-path: var(--cui-chamfer-xs);
  }

  .dcs-quick-resynth:hover {
    background: color-mix(in srgb, var(--cui-primary) 26%, transparent);
  }

  .dcs-cue-snippet {
    margin: 0;
    font-size: 0.74rem;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .dcs-editor-col {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    padding: 14px;
    background: color-mix(in srgb, var(--cui-surface-1, #090b10) 88%, transparent);
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-md);
  }

  .dcs-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: var(--cui-text-tertiary);
    text-align: center;
    padding: 40px 20px;
  }

  .dcs-empty strong {
    color: var(--cui-text-secondary);
    font-size: 0.9rem;
  }

  .dcs-empty p {
    margin: 0;
    font-size: 0.78rem;
  }

  .dcs-editor-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .dcs-editor-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .dcs-active-id {
    font-size: 0.88rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .dcs-active-range {
    font-size: 0.75rem;
    color: var(--cui-text-tertiary);
  }

  .dcs-sync-toggle {
    padding: 4px 10px;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-weight: 700;
    cursor: pointer;
    clip-path: var(--cui-chamfer-xs);
  }

  .dcs-sync-toggle.is-on {
    border-color: var(--cui-tone-primary-border);
    background: var(--cui-tone-primary-bg);
    color: var(--cui-primary);
  }

  .dcs-wave-stack {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .dcs-wave-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-0, #05070a) 82%, transparent);
    clip-path: var(--cui-chamfer-xs);
  }

  .dcs-wave-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .dcs-track-badge {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    padding: 2px 7px;
    border-radius: 3px;
  }

  .dcs-track-badge.is-orig {
    background: rgba(148, 163, 184, 0.16);
    color: #cbd5e1;
  }

  .dcs-track-badge.is-dub {
    background: rgba(56, 189, 248, 0.18);
    color: #38bdf8;
  }

  .dcs-wave-host {
    width: 100%;
    min-height: 54px;
  }

  .dcs-wave-fallback {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 6px;
    height: 54px;
    padding: 0 4px;
  }

  .dcs-fallback-bars {
    display: block;
    width: 100%;
    height: 22px;
    background: repeating-linear-gradient(
      90deg,
      rgba(148, 163, 184, 0.28) 0 3px,
      transparent 3px 6px
    );
    border-radius: 2px;
  }

  .dcs-wave-fallback.is-dub .dcs-fallback-bars {
    background: repeating-linear-gradient(
      90deg,
      rgba(56, 189, 248, 0.34) 0 3px,
      transparent 3px 6px
    );
  }

  .dcs-wave-fallback small {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-tertiary);
  }

  .dcs-source-box {
    padding: 8px 10px;
    border: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-2) 60%, transparent);
  }

  .dcs-source-box small {
    display: block;
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--cui-text-tertiary);
  }

  .dcs-source-box p {
    margin: 3px 0 0;
    font-size: 0.82rem;
    color: var(--cui-text-secondary);
  }

  .dcs-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .dcs-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .dcs-field span {
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
  }

  .dcs-textarea {
    resize: vertical;
    min-height: 76px;
    font-family: var(--cui-font-body);
  }

  .dcs-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: auto;
    padding-top: 8px;
    border-top: 1px solid var(--cui-line);
  }

  .dcs-actions-right {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .dcs-muted {
    margin: 12px 0;
    font-size: 0.78rem;
    color: var(--cui-text-tertiary);
  }

  .dcs-error {
    margin: 12px 0;
    font-size: 0.78rem;
    color: var(--cui-danger);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 960px) {
    .dcs-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
