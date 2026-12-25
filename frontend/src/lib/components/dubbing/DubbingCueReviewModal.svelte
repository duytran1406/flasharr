<script lang="ts">
  import { Lock, Music, Pause, Play, RefreshCw, Save, Sparkles, Unlock, Volume2 } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import {
    cueDubAudioUrl,
    cueOriginalAudioUrl,
    fetchJobCues,
    formatDubbingApiError,
    isActionableReviewCue,
    patchJobCues,
    remixJob,
    resynthCue,
    type DubbingCueItem,
  } from '$lib/api/dubbing';
  import { authStore } from '$lib/stores/auth.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { formatMsRange } from './dubbingManagementHelpers';
  import {
    formatSingingLockText,
    isCueSingingLocked,
    stripSingingSymbols,
  } from './dubbingReviewHelpers';

  interface Props {
    open: boolean;
    jobId: string | null;
    onClose: () => void;
    onChanged?: () => void;
  }

  let { open, jobId, onClose, onChanged }: Props = $props();

  let loading = $state(false);
  let error = $state('');
  let cues = $state<DubbingCueItem[]>([]);
  let tab = $state<'exceptions' | 'all'>('exceptions');

  let draftCharacter = $state<Record<number, string>>({});
  let draftText = $state<Record<number, string>>({});
  let previousCharacter = $state<Record<number, string>>({});
  let busyCueId = $state<number | null>(null);
  let remixing = $state(false);
  let audioBust = $state<Record<number, number>>({});

  let playingCueId = $state<number | null>(null);
  let playingKind = $state<'original' | 'dub' | null>(null);
  let audioSrc = $state<string | null>(null);
  let audioEl = $state<HTMLAudioElement | null>(null);
  let audioPlaying = $state(false);

  const readOnly = $derived(authStore.isViewer);
  const exceptionCues = $derived(cues.filter((c) => isActionableReviewCue(c)));
  const visibleCues = $derived(tab === 'exceptions' ? exceptionCues : cues);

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
    } catch (err) {
      error = formatDubbingApiError(err, 'Failed to load cues for this job.');
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (open && jobId) {
      tab = 'exceptions';
      playingCueId = null;
      playingKind = null;
      audioSrc = null;
      audioPlaying = false;
      void loadCues(jobId);
    }
  });

  function playCueAudio(cueId: number, kind: 'original' | 'dub') {
    if (!jobId) return;
    const bust = audioBust[cueId];
    const nextSrc =
      kind === 'original'
        ? cueOriginalAudioUrl(jobId, cueId, bust)
        : cueDubAudioUrl(jobId, cueId, bust);

    if (audioSrc === nextSrc && audioEl) {
      if (audioEl.paused) void audioEl.play().catch(() => {});
      else audioEl.pause();
      return;
    }

    playingCueId = cueId;
    playingKind = kind;
    audioSrc = nextSrc;
    queueMicrotask(() => {
      if (audioEl) {
        audioEl.load();
        void audioEl.play().catch(() => {});
      }
    });
  }

  function isCueLocked(cue: DubbingCueItem): boolean {
    return isCueSingingLocked({
      playbackPolicy: cue.playback_policy,
      characterName: draftCharacter[cue.cue_id] ?? cueCharacterValue(cue),
      text: draftText[cue.cue_id] ?? cueTextValue(cue),
    });
  }

  async function toggleSingingLock(cue: DubbingCueItem) {
    if (readOnly || !jobId) return;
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
        await patchJobCues(jobId, {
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
        await patchJobCues(jobId, {
          cue_id: cue.cue_id,
          character_name: nextChar || null,
          translated_text: cleanText,
          verified_by: 'user',
        });
        toasts.success(`Cue #${cue.cue_id} unlocked for dubbing.`);
      }
      await loadCues(jobId);
      onChanged?.();
    } catch (err) {
      toasts.error(formatDubbingApiError(err, `Failed to toggle singing lock on cue #${cue.cue_id}.`));
    } finally {
      busyCueId = null;
    }
  }

  async function handleHotRemix() {
    if (readOnly || !jobId) return;
    remixing = true;
    try {
      await remixJob(jobId, {});
      toasts.success('Triggered Hot Remix & republish.');
      onChanged?.();
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Failed to trigger Hot Remix.'));
    } finally {
      remixing = false;
    }
  }

  async function saveCue(cue: DubbingCueItem, shouldResynth: boolean) {
    if (readOnly || !jobId) return;
    if (shouldResynth && isCueLocked(cue)) {
      toasts.warning('Unlock singing cue before paying to re-synthesize.');
      return;
    }
    busyCueId = cue.cue_id;
    const charName = (draftCharacter[cue.cue_id] ?? '').trim() || null;
    const translated = (draftText[cue.cue_id] ?? '').trim();
    try {
      await patchJobCues(jobId, {
        cue_id: cue.cue_id,
        character_name: charName,
        translated_text: translated,
        verified_by: 'user',
      });
      if (shouldResynth) {
        await resynthCue(jobId, cue.cue_id, {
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
      await loadCues(jobId);
      onChanged?.();
    } catch (err) {
      toasts.error(formatDubbingApiError(err, `Failed to update cue #${cue.cue_id}.`));
    } finally {
      busyCueId = null;
    }
  }
</script>

<Modal
  {open}
  {onClose}
  size="xl"
  title="Cue Review & A/B Audio"
  subtitle={jobId ? `Job ${jobId}` : undefined}
>
  <div class="cr-root" class:is-readonly={readOnly}>
    <div class="cr-toolbar">
      <div class="cr-tabs" role="tablist" aria-label="Cue filter tabs">
        <button
          type="button"
          role="tab"
          aria-selected={tab === 'exceptions'}
          class="cr-tab"
          class:is-active={tab === 'exceptions'}
          onclick={() => (tab = 'exceptions')}
        >
          Exceptions / UNKNOWN
          <span class="mono cr-count">{exceptionCues.length}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === 'all'}
          class="cr-tab"
          class:is-active={tab === 'all'}
          onclick={() => (tab = 'all')}
        >
          All Cues
          <span class="mono cr-count">{cues.length}</span>
        </button>
      </div>
      {#if jobId}
        <div class="cr-toolbar-actions">
          {#if !readOnly}
            <Button variant="secondary" size="sm" loading={remixing} onclick={handleHotRemix}>
              <RefreshCw size={14} aria-hidden="true" /> Hot Remix
            </Button>
          {/if}
          <Button variant="ghost" size="sm" {loading} onclick={() => loadCues(jobId)}>
            <RefreshCw size={14} aria-hidden="true" /> Refresh
          </Button>
        </div>
      {/if}
    </div>

    <div class="cr-player" aria-label="A/B cue audio player">
      <div class="cr-player-meta">
        <Volume2 size={15} aria-hidden="true" />
        {#if playingCueId != null && playingKind}
          <span>
            Cue <strong class="mono">#{playingCueId}</strong> ·
            <Badge tone={playingKind === 'dub' ? 'primary' : 'neutral'} size="xs" mono>
              {playingKind === 'dub' ? 'DUB WAV' : 'ORIGINAL WAV'}
            </Badge>
          </span>
        {:else}
          <span class="cr-muted">Select Original or Dub on any cue to compare audio.</span>
        {/if}
      </div>
      <audio
        bind:this={audioEl}
        src={audioSrc ?? undefined}
        controls
        preload="none"
        class="cr-audio"
        onplay={() => (audioPlaying = true)}
        onpause={() => (audioPlaying = false)}
        onended={() => (audioPlaying = false)}
      ></audio>
    </div>

    {#if loading && cues.length === 0}
      <p class="cr-muted">Loading cues…</p>
    {:else if error}
      <p class="cr-error" role="alert">{error}</p>
    {:else if visibleCues.length === 0}
      <p class="cr-muted">
        {tab === 'exceptions'
          ? 'No exception or UNKNOWN cues found. Switch to All Cues to inspect every line.'
          : 'No cues available for this job.'}
      </p>
    {:else}
      <div class="cr-list">
        {#each visibleCues as cue (cue.cue_id)}
          {@const isBusy = busyCueId === cue.cue_id}
          {@const isOrigActive =
            playingCueId === cue.cue_id && playingKind === 'original' && audioPlaying}
          {@const isDubActive =
            playingCueId === cue.cue_id && playingKind === 'dub' && audioPlaying}
          {@const flagged = isActionableReviewCue(cue)}
          {@const locked = isCueLocked(cue)}
          <article class="cr-card" class:is-flagged={flagged} class:is-locked={locked}>
            <div class="cr-card-head">
              <div class="cr-card-badges">
                <span class="mono cr-cue-id">#{cue.cue_id}</span>
                <span class="mono cr-time">{formatMsRange(cue.start_ms, cue.end_ms)}</span>
                <Badge tone={flagged ? 'warning' : 'neutral'} size="xs" mono>
                  {cue.speaker_cluster || 'UNKNOWN'}
                </Badge>
                {#if locked}
                  <Badge tone="success" size="xs">
                    <Music size={11} aria-hidden="true" />
                    ♪ Keep Original (0 cr)
                  </Badge>
                {/if}
                {#if cue.assignment_status}
                  <Badge tone="info" size="xs" mono>{cue.assignment_status}</Badge>
                {/if}
              </div>
              <div class="cr-card-audio">
                <Button
                  variant={isOrigActive ? 'primary' : 'ghost'}
                  size="sm"
                  onclick={() => playCueAudio(cue.cue_id, 'original')}
                >
                  {#if isOrigActive}
                    <Pause size={13} aria-hidden="true" />
                  {:else}
                    <Play size={13} aria-hidden="true" />
                  {/if}
                  Original
                </Button>
                <Button
                  variant={isDubActive ? 'primary' : 'secondary'}
                  size="sm"
                  onclick={() => playCueAudio(cue.cue_id, 'dub')}
                >
                  {#if isDubActive}
                    <Pause size={13} aria-hidden="true" />
                  {:else}
                    <Play size={13} aria-hidden="true" />
                  {/if}
                  Dub
                </Button>
              </div>
            </div>

            {#if cue.source_text}
              <p class="cr-source">{cue.source_text}</p>
            {/if}

            <div class="cr-fields">
              <label class="cr-field cr-field-char">
                <span>Character</span>
                <input
                  type="text"
                  class="inset-input"
                  placeholder="Character name"
                  readonly={readOnly}
                  aria-readonly={readOnly ? 'true' : undefined}
                  value={draftCharacter[cue.cue_id] ?? ''}
                  oninput={(e) => {
                    if (readOnly) return;
                    draftCharacter = {
                      ...draftCharacter,
                      [cue.cue_id]: (e.currentTarget as HTMLInputElement).value,
                    };
                  }}
                />
              </label>
              <label class="cr-field cr-field-text">
                <span>Translated Text</span>
                <textarea
                  rows="2"
                  class="inset-input cr-textarea"
                  readonly={readOnly}
                  aria-readonly={readOnly ? 'true' : undefined}
                  value={draftText[cue.cue_id] ?? ''}
                  oninput={(e) => {
                    if (readOnly) return;
                    draftText = {
                      ...draftText,
                      [cue.cue_id]: (e.currentTarget as HTMLTextAreaElement).value,
                    };
                  }}></textarea>
              </label>
            </div>

            {#if !readOnly}
              <div class="cr-card-foot">
                <Button
                  variant={locked ? 'secondary' : 'ghost'}
                  size="sm"
                  loading={isBusy}
                  onclick={() => toggleSingingLock(cue)}
                >
                  {#if locked}
                    <Unlock size={13} aria-hidden="true" /> Unlock Dub
                  {:else}
                    <Lock size={13} aria-hidden="true" /> ♪ Lock Song
                  {/if}
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  loading={isBusy}
                  onclick={() => saveCue(cue, false)}
                >
                  <Save size={13} aria-hidden="true" /> Save ($0)
                </Button>
                <Button
                  variant="primary"
                  size="sm"
                  loading={isBusy}
                  disabled={locked || isBusy}
                  onclick={() => saveCue(cue, true)}
                >
                  <Sparkles size={13} aria-hidden="true" /> Save & Re-synth
                </Button>
              </div>
            {/if}
          </article>
        {/each}
      </div>
    {/if}
  </div>
</Modal>

<style>
  .cr-root {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .cr-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .cr-tabs {
    display: flex;
    gap: 4px;
    padding: 3px;
    border-radius: var(--cui-radius-control);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
  }

  .cr-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 8px;
    background: transparent;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .cr-tab:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .cr-tab:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }

  .cr-tab.is-active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-primary) 30%, transparent);
  }

  .cr-count {
    font-size: 11px;
    color: var(--cui-text-tertiary);
  }

  .cr-player {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 10px 12px;
    border-radius: var(--cui-radius-control);
    border: 1px solid var(--cui-line-strong);
    background: var(--cui-surface-1);
  }

  .cr-player-meta {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .cr-audio {
    height: 34px;
    max-width: 100%;
    flex: 1 1 260px;
  }

  .cr-muted {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .cr-error {
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    border: 1px solid var(--cui-tone-danger-border);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
    font-size: var(--cui-text-xs);
  }

  .cr-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .cr-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border-radius: 8px;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }

  .cr-toolbar-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .cr-card.is-locked {
    border-color: color-mix(in srgb, var(--cui-success) 50%, var(--cui-line));
  }

  .cr-card.is-flagged {
    border-color: color-mix(in srgb, var(--cui-warning) 45%, var(--cui-line));
  }

  .cr-card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .cr-card-badges,
  .cr-card-audio,
  .cr-card-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .cr-card-foot {
    justify-content: flex-end;
  }

  .cr-cue-id {
    font-weight: 700;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .cr-time {
    font-size: 11px;
    color: var(--cui-text-tertiary);
  }

  .cr-source {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .cr-fields {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr);
    gap: 8px;
  }

  @media (max-width: 680px) {
    .cr-fields {
      grid-template-columns: 1fr;
    }
  }

  .cr-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
  }

  .cr-textarea {
    resize: vertical;
    min-height: 52px;
  }

  .cr-root.is-readonly .inset-input {
    opacity: 0.82;
    cursor: default;
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
</style>
