<script lang="ts">
  import { Loader2, Lock, Pause, Play, RotateCcw, Unlock, X } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import LucianSwitch from '$lib/components/ui/LucianSwitch.svelte';
  import type { DubbingVoice, WizardCastingCharacter } from '$lib/api/dubbing';
  import { characterInitials, resolveCastImageUrl } from './dubbingCastHelpers';
  import type { SeriesBibleCharacterDraft } from './DubbingVoicePicker.svelte';

  interface Props {
    character: WizardCastingCharacter | null;
    draft: SeriesBibleCharacterDraft | null;
    voices: DubbingVoice[];
    assignedVoiceId: string;
    playingVoiceId: string | null;
    loadingVoiceId: string | null;
    brokenImages: Set<string>;
    onImageBroken: (url: string) => void;
    onPreviewVoice: (voiceId: string, sampleUrlHint?: string | null) => void;
    onAssignVoice: (characterId: string, voiceId: string) => void;
    onDraftChange: (characterId: string, patch: Partial<SeriesBibleCharacterDraft>) => void;
    onClose: () => void;
  }

  let {
    character,
    draft,
    voices,
    assignedVoiceId,
    playingVoiceId,
    loadingVoiceId,
    brokenImages,
    onImageBroken,
    onPreviewVoice,
    onAssignVoice,
    onDraftChange,
    onClose,
  }: Props = $props();

  const uid = $props.id();

  const displayName = $derived(
    character ? character.character_name || character.name || 'Character' : '',
  );
  const actorHint = $derived.by(() => {
    if (!character) return '';
    return [...(character.actor_names ?? []), ...(character.actors ?? [])]
      .filter(
        (s, idx, arr) => typeof s === 'string' && s.trim().length > 0 && arr.indexOf(s) === idx,
      )
      .join(', ');
  });
  const traits = $derived.by(() => {
    if (!character) return '';
    return [character.gender, character.age_group, character.role]
      .filter((s): s is string => typeof s === 'string' && s.trim().length > 0)
      .join(' · ');
  });
  const currentLocalized = $derived(draft?.localized_name ?? character?.localized_name ?? '');
  const currentPitch = $derived(
    draft?.pitch_shift ??
      (typeof character?.pitch_shift === 'number' && Number.isFinite(character.pitch_shift)
        ? character.pitch_shift
        : 1.0),
  );
  const currentLocked = $derived(draft?.locked ?? Boolean(character?.locked));
  const candidates = $derived(
    character && Array.isArray(character.top_candidates)
      ? character.top_candidates.slice(0, 3)
      : [],
  );

  const voiceOptions = $derived.by(() => {
    if (!character) return [{ value: '', label: 'Auto' }];
    const opts = [
      {
        value: '',
        label: character.recommended_voice_name
          ? `Auto (${character.recommended_voice_name})`
          : 'Auto',
      },
    ];
    const seen = new Set<string>(['']);
    if (character.voice_id && !voices.some((v) => v.voice_id === character.voice_id)) {
      seen.add(character.voice_id);
      opts.push({
        value: character.voice_id,
        label: `${character.voice_name || character.voice_id} (Saved)`,
      });
    }
    for (const v of voices) {
      if (seen.has(v.voice_id)) continue;
      seen.add(v.voice_id);
      opts.push({ value: v.voice_id, label: v.name });
    }
    return opts;
  });

  const rawCharImg = $derived(resolveCastImageUrl(character?.character_image_url, 'w185'));
  const rawActorImg = $derived(
    resolveCastImageUrl(character?.actor_image_url ?? character?.profile_path, 'w185'),
  );
  const charImg = $derived(rawCharImg && !brokenImages.has(rawCharImg) ? rawCharImg : null);
  const actorImg = $derived(rawActorImg && !brokenImages.has(rawActorImg) ? rawActorImg : null);
  const primaryImg = $derived(charImg || actorImg);
  const insetActorImg = $derived(charImg && actorImg && charImg !== actorImg ? actorImg : null);

  function shortVoiceName(name: string): string {
    const trimmed = name.trim();
    const dashIdx = trimmed.indexOf(' - ');
    return dashIdx > 0 ? trimmed.slice(0, dashIdx) : trimmed;
  }

  function handleResetToAuto() {
    if (!character) return;
    onAssignVoice(character.character_id, '');
    onDraftChange(character.character_id, {
      voice_id: '',
      voice_name: '',
      pitch_shift: 1.0,
      locked: false,
    });
  }
</script>

<Modal
  open={Boolean(character)}
  {onClose}
  size="md"
  noPad
  accent="var(--cui-primary)"
  ariaLabel="Edit Character Casting"
>
  {#snippet header()}
    {#if character}
      <div class="cm-header">
        <div class="cm-identity">
          <div class="cm-avatar">
            {#if primaryImg}
              <img
                src={primaryImg}
                alt={charImg ? displayName : actorHint || displayName}
                class="cm-avatar-img"
                onerror={() => onImageBroken(primaryImg)}
              />
            {:else}
              <span class="cm-avatar-fallback">{characterInitials(displayName)}</span>
            {/if}
            {#if insetActorImg}
              <span
                class="cm-avatar-inset"
                title={actorHint ? `Actor / Voice: ${actorHint}` : 'Actor / Voice'}
              >
                <img
                  src={insetActorImg}
                  alt={actorHint || displayName}
                  class="cm-avatar-img"
                  onerror={() => onImageBroken(insetActorImg)}
                />
              </span>
            {/if}
          </div>
          <div class="cm-title-wrap">
            <div class="cm-title-row">
              <h3 class="cm-title">{displayName}</h3>
              {#if currentLocked}
                <Badge tone="success" size="xs">
                  <Lock size={10} aria-hidden="true" />
                  Locked
                </Badge>
              {/if}
              {#if character.has_voiceprint}
                <Badge tone="info" size="xs">Voiceprint</Badge>
              {/if}
            </div>
            {#if actorHint || traits}
              <p class="cm-sub">
                {actorHint}{actorHint && traits ? ' · ' : ''}{traits}
              </p>
            {/if}
          </div>
        </div>
        <button type="button" class="cui-icon-button" aria-label="Close" onclick={onClose}>
          <X size={18} aria-hidden="true" />
        </button>
      </div>
    {/if}
  {/snippet}

  {#if character}
    <div class="cm-body">
      <div class="cm-field">
        <span class="cm-label">Assigned Voice</span>
        <div class="cm-voice-row">
          <div class="cm-voice-select">
            <LucianSelect
              id="{uid}-cast-modal-voice"
              ariaLabel="Assigned voice for {displayName}"
              options={voiceOptions}
              value={assignedVoiceId}
              onchange={(v) => {
                onAssignVoice(character.character_id, v);
                const hit = voices.find((x) => x.voice_id === v);
                onDraftChange(character.character_id, {
                  voice_id: v,
                  voice_name: hit?.name ?? '',
                });
              }}
            />
          </div>
          <Button
            variant={playingVoiceId === assignedVoiceId && assignedVoiceId ? 'secondary' : 'ghost'}
            size="sm"
            disabled={!assignedVoiceId || loadingVoiceId === assignedVoiceId}
            aria-label="Preview assigned voice"
            onclick={() => onPreviewVoice(assignedVoiceId, character.voice_sample_url)}
          >
            {#if loadingVoiceId === assignedVoiceId && assignedVoiceId}
              <Loader2 size={14} class="vp-spin" aria-hidden="true" />
            {:else if playingVoiceId === assignedVoiceId && assignedVoiceId}
              <Pause size={14} aria-hidden="true" />
            {:else}
              <Play size={14} aria-hidden="true" />
            {/if}
            Sample
          </Button>
        </div>
      </div>

      {#if candidates.length > 0}
        <div class="cm-field">
          <span class="cm-label">Top-3 Recommended Voices</span>
          <div class="cm-cands">
            {#each candidates as cand (cand.voice_id)}
              {@const candName = cand.voice_name || cand.name || cand.voice_id}
              {@const active = assignedVoiceId === cand.voice_id}
              <div class="cm-cand" class:is-active={active}>
                <button
                  type="button"
                  class="cm-cand-pick"
                  title={candName}
                  onclick={() => {
                    onAssignVoice(character.character_id, cand.voice_id);
                    onDraftChange(character.character_id, {
                      voice_id: cand.voice_id,
                      voice_name: candName,
                    });
                  }}
                >
                  {shortVoiceName(candName)}
                </button>
                <button
                  type="button"
                  class="cm-cand-play"
                  disabled={loadingVoiceId === cand.voice_id}
                  aria-label="Preview {candName}"
                  onclick={() => onPreviewVoice(cand.voice_id, cand.voice_sample_url)}
                >
                  {#if loadingVoiceId === cand.voice_id}
                    <Loader2 size={11} class="vp-spin" aria-hidden="true" />
                  {:else if playingVoiceId === cand.voice_id}
                    <Pause size={11} aria-hidden="true" />
                  {:else}
                    <Play size={11} aria-hidden="true" />
                  {/if}
                </button>
              </div>
            {/each}
          </div>
        </div>
      {/if}

      <label class="cm-field" for="{uid}-vn-name">
        <span class="cm-label">Custom Vietnamese Name</span>
        <input
          id="{uid}-vn-name"
          type="text"
          class="cui-field cm-input"
          placeholder="Optional localized display name..."
          value={currentLocalized}
          oninput={(e) =>
            onDraftChange(character.character_id, {
              localized_name: (e.currentTarget as HTMLInputElement).value,
            })}
        />
      </label>

      <div class="cm-field">
        <div class="cm-label-row">
          <label class="cm-label" for="{uid}-pitch">Pitch Shift</label>
          <span class="cm-pitch-val mono">{currentPitch.toFixed(2)}x</span>
        </div>
        <div class="cm-pitch-row">
          <input
            id="{uid}-pitch"
            type="range"
            min="0.7"
            max="1.4"
            step="0.05"
            value={currentPitch}
            class="cm-slider"
            oninput={(e) => {
              const n = Number.parseFloat((e.currentTarget as HTMLInputElement).value);
              if (Number.isFinite(n)) {
                onDraftChange(character.character_id, {
                  pitch_shift: Math.max(0.7, Math.min(1.4, n)),
                });
              }
            }}
          />
          <input
            type="number"
            min="0.7"
            max="1.4"
            step="0.05"
            class="cui-field cm-pitch-num mono"
            aria-label="Pitch shift value"
            value={currentPitch}
            oninput={(e) => {
              const n = Number.parseFloat((e.currentTarget as HTMLInputElement).value);
              if (Number.isFinite(n)) {
                onDraftChange(character.character_id, {
                  pitch_shift: Math.max(0.7, Math.min(1.4, n)),
                });
              }
            }}
          />
          <Button
            variant="ghost"
            size="sm"
            onclick={() => onDraftChange(character.character_id, { pitch_shift: 1.0 })}
          >
            1.00x
          </Button>
        </div>
      </div>

      <div class="cm-lock-row">
        <div class="cm-lock-copy">
          <span class="cm-lock-title">
            {#if currentLocked}
              <Lock size={13} aria-hidden="true" />
            {:else}
              <Unlock size={13} aria-hidden="true" />
            {/if}
            Lock character casting
          </span>
          <span class="cm-sub">Preserves this voice and name during AI draft regeneration</span>
        </div>
        <LucianSwitch
          id="{uid}-lock"
          checked={currentLocked}
          label="Lock character casting"
          offText="Unlocked"
          onText="Locked"
          onchange={(checked) => onDraftChange(character.character_id, { locked: checked })}
        />
      </div>
    </div>
  {/if}

  {#snippet footer()}
    <div class="cm-footer">
      <Button variant="ghost" size="sm" onclick={handleResetToAuto}>
        <RotateCcw size={13} aria-hidden="true" />
        Reset to Auto
      </Button>
      <Button variant="primary" size="sm" onclick={onClose}>Done</Button>
    </div>
  {/snippet}
</Modal>

<style>
  .cm-header {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.9rem 1.15rem;
    border-bottom: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }
  .cm-identity {
    display: flex;
    align-items: center;
    gap: 0.8rem;
    min-width: 0;
  }
  .cm-avatar {
    position: relative;
    width: 58px;
    height: 58px;
    flex: 0 0 58px;
    border-radius: 6px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 40%, var(--cui-line));
    background: var(--cui-surface-0);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .cm-avatar-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: top center;
    border-radius: 5px;
  }
  .cm-avatar-fallback {
    font-size: 1rem;
    font-weight: 700;
    color: var(--cui-primary);
  }
  .cm-avatar-inset {
    position: absolute;
    right: -6px;
    bottom: -6px;
    width: 24px;
    height: 24px;
    border-radius: 999px;
    border: 2px solid var(--cui-surface-1);
    box-shadow: 0 0 0 1px var(--cui-primary);
    overflow: hidden;
    background: var(--cui-surface-0);
  }
  .cm-avatar-inset .cm-avatar-img {
    border-radius: 999px;
  }
  .cm-title-wrap {
    min-width: 0;
  }
  .cm-title-row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    flex-wrap: wrap;
  }
  .cm-title {
    margin: 0;
    font: 700 var(--cui-text-md) / 1.25 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .cm-sub {
    margin: 0.18rem 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .cm-body {
    padding: 1rem 1.15rem;
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    overflow: visible;
  }
  .cm-field {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .cm-label-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .cm-label {
    font-size: 0.72rem;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .cm-voice-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .cm-voice-select {
    flex: 1;
    min-width: 0;
  }
  .cm-cands {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .cm-cand {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--cui-line);
    border-radius: 4px;
    background: var(--cui-surface-0);
  }
  .cm-cand.is-active {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
  }
  .cm-cand-pick,
  .cm-cand-play {
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font-size: 0.75rem;
    padding: 0.32rem 0.55rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
  }
  .cm-cand-play {
    border-left: 1px solid var(--cui-line);
    color: var(--cui-primary);
    padding-inline: 0.45rem;
  }
  .cm-cand-play:disabled {
    opacity: 0.5;
    cursor: wait;
  }
  .cm-input {
    width: 100%;
    font-size: var(--cui-text-sm);
  }
  .cm-pitch-val {
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
  }
  .cm-pitch-row {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }
  .cm-slider {
    flex: 1;
    accent-color: var(--cui-primary);
  }
  .cm-pitch-num {
    width: 72px;
    font-size: var(--cui-text-xs);
  }
  .cm-lock-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding-top: 0.75rem;
    border-top: 1px solid var(--cui-line);
  }
  .cm-lock-copy {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
  }
  .cm-lock-title {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
  }
  .cm-footer {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.8rem 1.15rem;
    border-top: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }
</style>
