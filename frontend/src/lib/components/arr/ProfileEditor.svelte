<script lang="ts">
  import {
    Brain,
    Check,
    Circle,
    CircleAlert,
    CircleCheck,
    Copy,
    Layers,
    Plus,
    Save,
    SlidersHorizontal,
    Trash2,
    X,
  } from 'lucide-svelte';
  /**
   * Authentic Sonarr/Radarr Quality Profiles Tile Grid + Modal Editor (`ProfileEditor.svelte`).
   * Renders each Quality Profile as a clickable tile showing allowed quality rungs,
   * highlighted Cutoff pill, and HolyArrs trait/CF badges, followed by a `+` Add Profile
   * tile. Clicking any tile opens a `<Modal>` with `Delete` on the left and `Cancel`/`Save`
   * on the right.
   */
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { ApiError } from '$lib/api/errors';
  import type { CustomFormatRuleDto } from '$lib/api/generated/CustomFormatRuleDto';
  import type { ProfileScoringRulesDto } from '$lib/api/generated/ProfileScoringRulesDto';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import { toasts } from '$lib/stores/toasts';
  import {
    buildScoringRulesPayload,
    CUSTOM_FORMAT_TRAITS,
    encodeQualityProfileItems,
    parseQualityProfileModel,
    QUALITY_RUNG_CATALOG,
    STARTER_QUALITY_PRESETS,
    summarizeQualityProfile,
    type CustomFormatWeightKey,
    type CustomFormatWeightsMap,
    type ParsedQualityProfileModel,
    type StarterQualityPreset,
  } from './arrOpsHelpers';

  interface Props {
    profiles: QualityProfileDto[];
    mediaScope?: 'movie' | 'series';
    selectedProfileId?: number | null;
    rulesById?: Record<number, ProfileScoringRulesDto | undefined>;
    loading?: boolean;
    onSave: (
      profile: QualityProfileDto,
      rulesPayload: ProfileScoringRulesDto,
    ) => Promise<QualityProfileDto | void> | void;
    onRemove: (id: number) => Promise<void> | void;
  }

  let {
    profiles,
    mediaScope = 'movie',
    selectedProfileId = $bindable<number | null>(null),
    rulesById = {},
    loading = false,
    onSave,
    onRemove,
  }: Props = $props();

  const TIER_GROUPS: readonly {
    tier: '2160p' | '1080p' | '720p';
    title: string;
    subtitle: string;
  }[] = [
    {
      tier: '2160p',
      title: '4K Ultra-HD (2160p)',
      subtitle: 'Home theater 4K WEB-DL, Blu-ray & lossless Remux',
    },
    {
      tier: '1080p',
      title: 'Full-HD (1080p)',
      subtitle: 'Standard crisp streaming & Blu-ray editions',
    },
    {
      tier: '720p',
      title: 'HD (720p)',
      subtitle: 'Compact fallback when 1080p/4K is not out yet',
    },
  ];

  const LEGACY_SD_RUNGS = QUALITY_RUNG_CATALOG.filter((r) => r.tier === 'sd');

  let modalOpen = $state(false);
  let editingId = $state(0);
  let draftName = $state('');
  let draftRungs = $state<string[]>([...STARTER_QUALITY_PRESETS[0]!.rungs]);
  let draftCutoff = $state(STARTER_QUALITY_PRESETS[0]!.cutoff);
  let draftUpgradeAllowed = $state(true);
  let draftMinScore = $state(0);
  let draftCutoffScoreInput = $state('');
  let draftWeights = $state<CustomFormatWeightsMap>({ ...STARTER_QUALITY_PRESETS[0]!.weights });
  let draftCustomFormats = $state<CustomFormatRuleDto[]>([]);
  let advancedJsonDraft = $state('');
  let jsonParseError = $state('');

  let saving = $state(false);
  let deleting = $state(false);
  let confirmingDelete = $state(false);
  let formError = $state('');

  const parsedProfiles = $derived<ParsedQualityProfileModel[]>(
    profiles.map((dto) => parseQualityProfileModel(dto, rulesById[dto.id] ?? null)),
  );

  $effect(() => {
    if (profiles.length === 0) {
      selectedProfileId = null;
      return;
    }
    if (!selectedProfileId || !profiles.some((p) => p.id === selectedProfileId)) {
      selectedProfileId = profiles[0]!.id;
    }
  });

  const liveDraftSummary = $derived(
    summarizeQualityProfile({
      rungs: draftRungs,
      cutoff: draftCutoff,
      upgradeAllowed: draftUpgradeAllowed,
      weights: draftWeights,
      customFormatsCount: draftCustomFormats.length,
    }),
  );

  const currentJsonPreview = $derived.by(() => {
    const parsedCutoffScore = draftCutoffScoreInput.trim()
      ? Number.parseInt(draftCutoffScoreInput.trim(), 10)
      : null;
    const payload = buildScoringRulesPayload(
      editingId,
      draftName || 'Untitled Profile',
      draftCutoff,
      draftUpgradeAllowed,
      draftMinScore,
      parsedCutoffScore !== null && Number.isFinite(parsedCutoffScore) ? parsedCutoffScore : null,
      draftWeights,
      draftCustomFormats,
    );
    return JSON.stringify(payload, null, 2);
  });

  function syncAdvancedJsonText(): void {
    advancedJsonDraft = currentJsonPreview;
    jsonParseError = '';
  }

  function ensureValidCutoff(): void {
    if (draftRungs.length === 0) {
      draftCutoff = '';
      return;
    }
    if (!draftRungs.includes(draftCutoff)) {
      draftCutoff = draftRungs[draftRungs.length - 1]!;
    }
  }

  function openNewModal(preset: StarterQualityPreset = STARTER_QUALITY_PRESETS[0]!): void {
    const collision = profiles.some(
      (p) => p.name.trim().toLowerCase() === preset.name.toLowerCase(),
    );
    editingId = 0;
    draftName = collision ? `${preset.name} Custom` : preset.name;
    draftRungs = [...preset.rungs];
    draftCutoff = preset.cutoff;
    draftUpgradeAllowed = preset.upgradeAllowed;
    draftMinScore = preset.minCustomScore;
    draftCutoffScoreInput =
      preset.cutoffCustomScore !== null ? String(preset.cutoffCustomScore) : '';
    draftWeights = { ...preset.weights };
    draftCustomFormats = [];
    formError = '';
    confirmingDelete = false;
    modalOpen = true;
    queueMicrotask(syncAdvancedJsonText);
  }

  function applyPresetIntoDraft(preset: StarterQualityPreset): void {
    if (editingId === 0) {
      const collision = profiles.some(
        (p) => p.name.trim().toLowerCase() === preset.name.toLowerCase(),
      );
      draftName = collision ? `${preset.name} Custom` : preset.name;
    }
    draftRungs = [...preset.rungs];
    draftCutoff = preset.cutoff;
    draftUpgradeAllowed = preset.upgradeAllowed;
    draftMinScore = preset.minCustomScore;
    draftCutoffScoreInput =
      preset.cutoffCustomScore !== null ? String(preset.cutoffCustomScore) : '';
    draftWeights = { ...preset.weights };
    formError = '';
    queueMicrotask(syncAdvancedJsonText);
  }

  function openEditModal(model: ParsedQualityProfileModel): void {
    selectedProfileId = model.id;
    editingId = model.id;
    draftName = model.name;
    draftRungs = [...model.rungs];
    draftCutoff = model.cutoff;
    draftUpgradeAllowed = model.upgradeAllowed;
    draftMinScore = model.minCustomScore;
    draftCutoffScoreInput = model.cutoffCustomScore !== null ? String(model.cutoffCustomScore) : '';
    draftWeights = { ...model.weights };
    draftCustomFormats = [...model.customFormats];
    formError = '';
    confirmingDelete = false;
    modalOpen = true;
    queueMicrotask(syncAdvancedJsonText);
  }

  function closeModal(): void {
    if (saving || deleting) return;
    modalOpen = false;
    editingId = 0;
    confirmingDelete = false;
    formError = '';
    jsonParseError = '';
  }

  function toggleRung(rungId: string): void {
    if (draftRungs.includes(rungId)) {
      draftRungs = draftRungs.filter((id) => id !== rungId);
    } else {
      const targetPts = QUALITY_RUNG_CATALOG.find((r) => r.id === rungId)?.points ?? 100;
      const insertAt = draftRungs.findIndex(
        (existing) =>
          (QUALITY_RUNG_CATALOG.find((r) => r.id === existing)?.points ?? 0) > targetPts,
      );
      if (insertAt === -1) {
        draftRungs = [...draftRungs, rungId];
      } else {
        const copy = [...draftRungs];
        copy.splice(insertAt, 0, rungId);
        draftRungs = copy;
      }
    }
    ensureValidCutoff();
    queueMicrotask(syncAdvancedJsonText);
  }

  function toggleTierGroup(tier: '2160p' | '1080p' | '720p'): void {
    const tierIds = QUALITY_RUNG_CATALOG.filter((r) => r.tier === tier).map((r) => r.id);
    const allSelected = tierIds.every((id) => draftRungs.includes(id));
    if (allSelected) {
      draftRungs = draftRungs.filter((id) => !tierIds.includes(id));
    } else {
      for (const id of tierIds) {
        if (!draftRungs.includes(id)) toggleRung(id);
      }
    }
    ensureValidCutoff();
    queueMicrotask(syncAdvancedJsonText);
  }

  function setTraitWeight(key: CustomFormatWeightKey, rawValue: number): void {
    const clamped = Math.max(
      -10000,
      Math.min(1000, Number.isFinite(rawValue) ? Math.trunc(rawValue) : 0),
    );
    draftWeights = { ...draftWeights, [key]: clamped };
    queueMicrotask(syncAdvancedJsonText);
  }

  function applyEditedJson(): void {
    jsonParseError = '';
    try {
      const parsed = JSON.parse(advancedJsonDraft) as Partial<ProfileScoringRulesDto>;
      if (typeof parsed !== 'object' || parsed === null) {
        jsonParseError = 'JSON must be a profile scoring object.';
        return;
      }
      if (typeof parsed.name === 'string' && parsed.name.trim()) draftName = parsed.name.trim();
      if (typeof parsed.cutoff_quality === 'string' && draftRungs.includes(parsed.cutoff_quality)) {
        draftCutoff = parsed.cutoff_quality;
      }
      if (typeof parsed.upgrade_allowed === 'boolean') draftUpgradeAllowed = parsed.upgrade_allowed;
      if (typeof parsed.min_custom_score === 'number') draftMinScore = parsed.min_custom_score;
      if (parsed.cutoff_custom_score === null) draftCutoffScoreInput = '';
      else if (typeof parsed.cutoff_custom_score === 'number') {
        draftCutoffScoreInput = String(parsed.cutoff_custom_score);
      }
      const nextWeights = { ...draftWeights };
      for (const trait of CUSTOM_FORMAT_TRAITS) {
        const val = parsed[trait.key];
        if (typeof val === 'number' && Number.isFinite(val)) {
          nextWeights[trait.key] = Math.trunc(val);
        }
      }
      draftWeights = nextWeights;
      if (Array.isArray(parsed.custom_formats)) {
        draftCustomFormats = parsed.custom_formats;
      }
      toasts.success('Applied Advanced Scoring JSON into visual form.');
    } catch {
      jsonParseError = 'Invalid JSON syntax. Check brackets and commas, then try again.';
    }
  }

  async function copyJsonToClipboard(): Promise<void> {
    try {
      await navigator.clipboard.writeText(currentJsonPreview);
      toasts.success('Copied profile scoring JSON.');
    } catch {
      toasts.error('Clipboard access unavailable in this browser context.');
    }
  }

  function extractError(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message;
    if (err instanceof Error && err.message.trim()) return err.message;
    return fallback;
  }

  async function submitProfile(): Promise<void> {
    formError = '';
    const trimmedName = draftName.trim();
    if (!trimmedName) {
      formError = 'Enter a descriptive profile name before saving.';
      return;
    }
    if (draftRungs.length === 0) {
      formError = 'Enable at least one resolution pill so Flasharr knows what to accept.';
      return;
    }
    const duplicate = profiles.find(
      (p) => p.id !== editingId && p.name.trim().toLowerCase() === trimmedName.toLowerCase(),
    );
    if (duplicate) {
      formError = `A profile named "${trimmedName}" already exists. Choose another name or edit "${duplicate.name}".`;
      return;
    }

    const cutoffToSave = draftRungs.includes(draftCutoff)
      ? draftCutoff
      : draftRungs[draftRungs.length - 1]!;
    const parsedCutoffScore = draftCutoffScoreInput.trim()
      ? Number.parseInt(draftCutoffScoreInput.trim(), 10)
      : null;

    const profileDto: QualityProfileDto = {
      id: editingId,
      name: trimmedName,
      items: encodeQualityProfileItems(draftRungs, cutoffToSave, draftUpgradeAllowed, draftWeights),
    };
    const rulesPayload = buildScoringRulesPayload(
      editingId,
      trimmedName,
      cutoffToSave,
      draftUpgradeAllowed,
      draftMinScore,
      parsedCutoffScore !== null && Number.isFinite(parsedCutoffScore) ? parsedCutoffScore : null,
      draftWeights,
      draftCustomFormats,
    );

    saving = true;
    try {
      const saved = await onSave(profileDto, rulesPayload);
      if (saved && typeof saved.id === 'number') {
        selectedProfileId = saved.id;
      }
      modalOpen = false;
      editingId = 0;
    } catch (err) {
      formError = extractError(
        err,
        'Could not save quality profile. Check your settings and try again.',
      );
    } finally {
      saving = false;
    }
  }

  async function handleConfirmDelete(): Promise<void> {
    if (editingId <= 0) return;
    formError = '';
    deleting = true;
    try {
      await onRemove(editingId);
      modalOpen = false;
      editingId = 0;
      confirmingDelete = false;
    } catch (err) {
      confirmingDelete = false;
      const msg = extractError(
        err,
        `Could not delete "${draftName}". Reassign titles using this profile in Library before removing it.`,
      );
      formError = msg;
    } finally {
      deleting = false;
    }
  }

  function compactRungLabel(id: string): string {
    return QUALITY_RUNG_CATALOG.find((r) => r.id === id)?.label ?? id;
  }
</script>

<div class="qp-card arr-tile-grid" role="list" aria-label="Configured quality profiles">
  {#each parsedProfiles as model (model.id)}
    {@const isSelected = selectedProfileId === model.id}
    {@const activeBoosts = CUSTOM_FORMAT_TRAITS.filter((t) => model.weights[t.key] !== 0)}
    {@const displayRungs = model.rungs.slice(-5)}
    {@const extraRungs = Math.max(0, model.rungs.length - displayRungs.length)}
    <div class="arr-tile" class:is-selected={isSelected} role="listitem">
      <button
        type="button"
        class="tile-hit"
        aria-label={`Edit quality profile ${model.name}`}
        onclick={() => openEditModal(model)}
      >
        <div class="tile-top">
          <strong class="tile-name">{model.name}</strong>
          <Badge
            variant={model.upgradeAllowed ? 'success' : 'grey'}
            size="xs"
            text={model.upgradeAllowed ? 'Upgrades On' : 'Upgrades Off'}
          />
        </div>

        <div class="rung-tag-strip">
          {#if extraRungs > 0}
            <span class="mini-rung muted">+{extraRungs} lower</span>
          {/if}
          {#each displayRungs as rungId (rungId)}
            {@const isCutoff = rungId === model.cutoff}
            <span
              class="mini-rung"
              class:is-cutoff={isCutoff}
              title={isCutoff ? `Cutoff (Upgrade Until): ${rungId}` : rungId}
            >
              {#if isCutoff}★{/if}
              {compactRungLabel(rungId)}
            </span>
          {/each}
        </div>

        <div class="trait-tag-strip">
          {#each activeBoosts.slice(0, 3) as trait (trait.key)}
            {@const pts = model.weights[trait.key]}
            <span class="mini-trait" class:neg={pts < 0}>
              {trait.shortLabel}
              {pts > 0 ? `+${pts}` : pts}
            </span>
          {/each}
          {#if model.customFormats.length > 0}
            <span class="mini-cf">{model.customFormats.length} TRaSH CFs</span>
          {/if}
        </div>
      </button>

      <div class="tile-subbar">
        <button
          type="button"
          class="sync-target-btn"
          class:active={isSelected}
          onclick={() => (selectedProfileId = model.id)}
        >
          <span class="dot" aria-hidden="true"></span>
          <span>{isSelected ? 'TRaSH Sync Target' : 'Target for TRaSH'}</span>
        </button>
        <span class="edit-cue" aria-hidden="true">
          <SlidersHorizontal size={16} aria-hidden="true" />
        </span>
      </div>
    </div>
  {/each}

  <button
    type="button"
    class="arr-add-tile"
    disabled={loading || saving}
    aria-label={`Add ${mediaScope === 'movie' ? 'Movie' : 'TV Series'} quality profile`}
    onclick={() => openNewModal(STARTER_QUALITY_PRESETS[0]!)}
  >
    <span class="add-plus"><Plus size={24} aria-hidden="true" /></span>
    <strong>Add Quality Profile</strong>
    <span class="add-hint">4 HolyArrs 1-click starter presets</span>
  </button>
</div>

<Modal
  open={modalOpen}
  onClose={closeModal}
  maxWidth="900px"
  accent="var(--cui-primary)"
  ariaLabel={editingId === 0 ? 'Add Quality Profile' : `Edit Quality Profile - ${draftName}`}
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><Layers size={18} aria-hidden="true" /></span>
          <h3>
            {editingId === 0 ? 'Add Quality Profile' : `Edit Quality Profile - ${draftName}`}
          </h3>
          <Badge
            variant="primary"
            size="xs"
            text={mediaScope === 'movie' ? 'MOVIES' : 'TV SERIES'}
          />
        </div>
        <p class="modal-sub">
          Allowed qualities, Upgrade-Until (Cutoff) target, and language / HDR / Atmos format
          scores.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close quality profile editor"
        disabled={saving || deleting}
        onclick={closeModal}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <form
    class="editor-panel"
    onsubmit={(e) => {
      e.preventDefault();
      void submitProfile();
    }}
    aria-label="Quality profile editor"
  >
    <div class="presets-strip">
      <span class="mono-caption">1-CLICK STARTER PRESETS:</span>
      <div class="preset-cards-mini">
        {#each STARTER_QUALITY_PRESETS as preset (preset.id)}
          <button
            type="button"
            class="preset-mini-card"
            onclick={() => applyPresetIntoDraft(preset)}
          >
            <div class="preset-mini-top">
              <strong>{preset.name}</strong>
              <Badge variant={preset.badgeVariant} size="xs" text={preset.tagline} />
            </div>
            <small>Cutoff: {preset.cutoff}</small>
          </button>
        {/each}
      </div>
    </div>

    <div class="verdict-preview">
      <Brain size={16} aria-hidden="true" />
      <div>
        <strong>Scoring behavior:</strong>
        <p>{liveDraftSummary}</p>
      </div>
    </div>

    <div class="editor-top-grid">
      <label class="field-block" for="qp-name-input">
        <span class="field-label">NAME</span>
        <input
          id="qp-name-input"
          class="cyber-input"
          type="text"
          bind:value={draftName}
          placeholder="e.g. Living Room 4K Dolby Vision"
          autocomplete="off"
          required
        />
      </label>

      <label class="field-block" for="qp-cutoff-select">
        <span class="field-label">UPGRADE UNTIL (CUTOFF)</span>
        <select
          id="qp-cutoff-select"
          class="cyber-select"
          bind:value={draftCutoff}
          disabled={draftRungs.length === 0}
          onchange={() => queueMicrotask(syncAdvancedJsonText)}
        >
          {#if draftRungs.length === 0}
            <option value="">Select allowed qualities below first</option>
          {:else}
            {#each QUALITY_RUNG_CATALOG.filter((r) => draftRungs.includes(r.id)) as rung (rung.id)}
              <option value={rung.id}>
                {rung.label} ({rung.sourceLabel})
              </option>
            {/each}
          {/if}
        </select>
      </label>

      <div class="field-block">
        <span class="field-label">UPGRADES ALLOWED</span>
        <label class="upgrade-check">
          <input
            type="checkbox"
            bind:checked={draftUpgradeAllowed}
            onchange={() => queueMicrotask(syncAdvancedJsonText)}
          />
          <span>
            Upgrade until <b>{draftCutoff || 'Cutoff'}</b> is met
          </span>
        </label>
      </div>
    </div>

    <div class="ladder-section">
      <div class="section-caption-row">
        <span class="section-caption">QUALITIES (ORDERED LOW → HIGH)</span>
        <span class="section-hint">{draftRungs.length} allowed</span>
      </div>

      <div class="tier-groups">
        {#each TIER_GROUPS as group (group.tier)}
          {@const tierRungs = QUALITY_RUNG_CATALOG.filter((r) => r.tier === group.tier)}
          {@const allOn = tierRungs.every((r) => draftRungs.includes(r.id))}
          <div class="tier-card">
            <div class="tier-head">
              <div>
                <strong>{group.title}</strong>
                <span>{group.subtitle}</span>
              </div>
              <button
                type="button"
                class="tier-toggle-btn"
                onclick={() => toggleTierGroup(group.tier)}
              >
                {allOn ? 'Unselect Tier' : 'Allow All'}
              </button>
            </div>

            <div class="rung-pills">
              {#each tierRungs as rung (rung.id)}
                {@const active = draftRungs.includes(rung.id)}
                {@const isCutoff = active && draftCutoff === rung.id}
                <button
                  type="button"
                  class="rung-pill"
                  class:active
                  class:is-cutoff={isCutoff}
                  aria-pressed={active}
                  onclick={() => toggleRung(rung.id)}
                >
                  <span class="rung-check"
                    >{#if active}<CircleCheck size={18} aria-hidden="true" />{:else}<Circle
                        size={18}
                        aria-hidden="true"
                      />{/if}</span
                  >
                  <span>{rung.label}</span>
                  {#if isCutoff}
                    <span class="cutoff-tag">CUTOFF</span>
                  {/if}
                </button>
              {/each}
            </div>
          </div>
        {/each}
      </div>

      <details class="legacy-sd-disclosure">
        <summary>
          SD &amp; Legacy Qualities (480p, DVD, CAM — {LEGACY_SD_RUNGS.filter((r) =>
            draftRungs.includes(r.id),
          ).length} enabled)
        </summary>
        <div class="rung-pills sd-pills">
          {#each LEGACY_SD_RUNGS as rung (rung.id)}
            {@const active = draftRungs.includes(rung.id)}
            <button
              type="button"
              class="rung-pill"
              class:active
              aria-pressed={active}
              onclick={() => toggleRung(rung.id)}
            >
              <span class="rung-check"
                >{#if active}<CircleCheck size={18} aria-hidden="true" />{:else}<Circle
                    size={18}
                    aria-hidden="true"
                  />{/if}</span
              >
              <span>{rung.label}</span>
            </button>
          {/each}
        </div>
      </details>
    </div>

    <div class="traits-section">
      <div class="section-caption-row">
        <span class="section-caption">CUSTOM FORMAT &amp; LANGUAGE SCORES</span>
        <span class="section-hint">Positive = prefer · Negative = penalize / veto</span>
      </div>

      <div class="traits-grid">
        {#each CUSTOM_FORMAT_TRAITS as trait (trait.key)}
          {@const val = draftWeights[trait.key]}
          <div class="trait-tile" class:boosted={val > 0} class:penalized={val < 0}>
            <div class="trait-top">
              <span class="trait-name">{trait.label}</span>
              <Badge
                variant={val > 0 ? trait.badgeVariant : val < 0 ? 'danger' : 'grey'}
                size="xs"
                text={val > 0 ? `+${val}` : val < 0 ? `${val}` : '0'}
              />
            </div>
            <div class="trait-controls">
              <button
                type="button"
                class="quick-score-btn"
                class:selected={val === 0}
                onclick={() => setTraitWeight(trait.key, 0)}
              >
                0
              </button>
              <button
                type="button"
                class="quick-score-btn"
                class:selected={val === trait.recommendedBoost}
                onclick={() => setTraitWeight(trait.key, trait.recommendedBoost)}
              >
                +{trait.recommendedBoost}
              </button>
              <input
                type="number"
                class="score-input"
                aria-label={`${trait.shortLabel} custom score`}
                value={val}
                min="-10000"
                max="1000"
                step="5"
                oninput={(e) =>
                  setTraitWeight(
                    trait.key,
                    Number.parseInt((e.currentTarget as HTMLInputElement).value, 10) || 0,
                  )}
              />
            </div>
          </div>
        {/each}
      </div>

      <div class="thresholds-grid">
        <label class="field-block" for="qp-min-score">
          <span class="field-label">MINIMUM CUSTOM FORMAT SCORE</span>
          <input
            id="qp-min-score"
            class="cyber-input mono-input"
            type="number"
            step="5"
            bind:value={draftMinScore}
            oninput={() => queueMicrotask(syncAdvancedJsonText)}
          />
        </label>

        <label class="field-block" for="qp-cutoff-score">
          <span class="field-label">UPGRADE UNTIL CUSTOM FORMAT SCORE</span>
          <input
            id="qp-cutoff-score"
            class="cyber-input mono-input"
            type="number"
            step="10"
            bind:value={draftCutoffScoreInput}
            placeholder="No custom score cap"
            oninput={() => queueMicrotask(syncAdvancedJsonText)}
          />
        </label>
      </div>
    </div>

    <details class="advanced-json-disclosure" ontoggle={() => syncAdvancedJsonText()}>
      <summary>Advanced Profile Scoring JSON</summary>
      <div class="advanced-json-body">
        <textarea
          class="json-textarea"
          rows="6"
          aria-label="Advanced profile scoring rules JSON"
          bind:value={advancedJsonDraft}></textarea>
        {#if jsonParseError}
          <p class="json-error" role="alert">{jsonParseError}</p>
        {/if}
        <div class="json-actions">
          <Button variant="ghost" size="sm" onclick={copyJsonToClipboard}
            ><Copy size={16} aria-hidden="true" />
            Copy JSON
          </Button>
          <Button variant="ghost" size="sm" onclick={applyEditedJson}
            ><Check size={16} aria-hidden="true" />
            Apply JSON
          </Button>
        </div>
      </div>
    </details>

    {#if formError}
      <div class="inline-alert" role="alert" data-testid="profile-delete-error">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{formError}</span>
      </div>
    {/if}
  </form>

  {#snippet footer()}
    <div class="arr-modal-footer">
      <div class="footer-left">
        {#if editingId > 0}
          {#if confirmingDelete}
            <Button
              variant="danger"
              size="sm"
              loading={deleting}
              onclick={() => void handleConfirmDelete()}
              ><Trash2 size={16} aria-hidden="true" />
              Confirm Delete
            </Button>
            <Button
              variant="ghost"
              size="sm"
              disabled={deleting}
              onclick={() => (confirmingDelete = false)}
            >
              Keep
            </Button>
          {:else}
            <Button
              variant="danger"
              size="sm"
              disabled={saving || deleting}
              onclick={() => (confirmingDelete = true)}
              ><Trash2 size={16} aria-hidden="true" />
              Delete
            </Button>
          {/if}
        {/if}
      </div>
      <div class="footer-right">
        <Button variant="ghost" size="sm" disabled={saving || deleting} onclick={closeModal}>
          Cancel
        </Button>
        <Button
          variant="primary"
          size="sm"
          loading={saving}
          disabled={deleting}
          onclick={() => void submitProfile()}
          ><Save size={16} aria-hidden="true" />
          Save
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
    min-height: 144px;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    overflow: hidden;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-tile:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-glass));
  }

  .arr-tile.is-selected {
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    box-shadow: var(--cui-shadow-glass);
  }

  .tile-hit {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0.55rem;
    padding: 0.85rem 1rem 0.65rem;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: start;
    cursor: pointer;
    min-width: 0;
  }

  .tile-hit:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
    box-shadow: none;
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
    font-size: 0.95rem;
    color: var(--cui-text-primary);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .rung-tag-strip,
  .trait-tag-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .mini-rung {
    padding: 2px 6px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    color: var(--cui-text-secondary);
  }

  .mini-rung.muted {
    color: var(--cui-text-tertiary);
  }

  .mini-rung.is-cutoff {
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 48%, var(--cui-glass-border));
    color: var(--cui-primary);
    font-weight: 800;
  }

  .mini-trait {
    padding: 1px 6px;
    border-radius: var(--cui-radius-full);
    background: color-mix(in srgb, var(--cui-secondary) 11%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 28%, transparent);
    font-family: var(--cui-font-mono);
    font-size: 0.63rem;
    color: var(--cui-secondary);
  }

  .mini-trait.neg {
    background: color-mix(in srgb, var(--cui-danger) 11%, transparent);
    border-color: color-mix(in srgb, var(--cui-danger) 28%, transparent);
    color: var(--cui-danger);
  }

  .mini-cf {
    padding: 1px 6px;
    border-radius: var(--cui-radius-full);
    background: color-mix(in srgb, var(--cui-info) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-info) 30%, transparent);
    font-family: var(--cui-font-mono);
    font-size: 0.63rem;
    color: var(--cui-info);
  }

  .tile-subbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.38rem 0.85rem;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 68%, transparent);
  }

  .sync-target-btn {
    display: inline-flex;
    align-items: center;
    min-height: 28px;
    gap: 5px;
    padding: 2px 6px;
    border: 0;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 700;
    cursor: pointer;
  }

  .sync-target-btn:hover {
    color: var(--cui-text-primary);
  }

  .sync-target-btn.active {
    color: var(--cui-primary);
  }

  .sync-target-btn .dot {
    width: 6px;
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: currentColor;
  }

  .edit-cue {
    color: var(--cui-text-tertiary);
    display: inline-flex;
  }

  .arr-add-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 144px;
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
    font-size: 1.8rem;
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

  .editor-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .presets-strip {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .preset-cards-mini {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(185px, 1fr));
    gap: 6px;
  }

  .preset-mini-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 0.5rem 0.65rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    text-align: start;
    cursor: pointer;
  }

  .preset-mini-card:hover {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
  }

  .preset-mini-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    gap: 4px;
    font-size: var(--cui-text-xs);
  }

  .preset-mini-card small {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
  }

  .mono-caption,
  .field-label,
  .section-caption {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .verdict-preview {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    font-size: var(--cui-text-xs);
  }

  .verdict-preview :global(svg) {
    color: var(--cui-primary);
  }

  .verdict-preview p {
    margin: 2px 0 0;
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .editor-top-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
    gap: var(--cui-space-sm);
  }

  .field-block {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }

  .cyber-input,
  .cyber-select {
    min-height: 40px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    min-width: 0;
  }

  .cyber-select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  .mono-input {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .upgrade-check {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 40px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .upgrade-check input {
    width: 18px;
    height: 18px;
    accent-color: var(--cui-primary);
    flex-shrink: 0;
  }

  .upgrade-check b {
    color: var(--cui-text-primary);
  }

  .ladder-section,
  .traits-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .section-caption-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .section-hint {
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
  }

  .tier-groups {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .tier-card {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .tier-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .tier-head strong {
    display: block;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .tier-head span {
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
  }

  .tier-toggle-btn {
    min-height: 28px;
    padding: 0 0.6rem;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    font-weight: 700;
    cursor: pointer;
  }

  .tier-toggle-btn:hover {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
  }

  .rung-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .rung-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 30px;
    padding: 0 0.6rem;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.69rem;
    cursor: pointer;
  }

  .rung-pill.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    border-color: var(--cui-glass-border-active);
  }

  .rung-pill.is-cutoff {
    border-color: var(--cui-secondary);
  }

  .rung-check {
    font-size: 0.9rem;
  }

  .cutoff-tag {
    padding: 1px 5px;
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-secondary) 20%, transparent);
    color: var(--cui-secondary);
    font-size: 0.58rem;
    font-weight: 800;
  }

  .legacy-sd-disclosure,
  .advanced-json-disclosure {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .legacy-sd-disclosure summary,
  .advanced-json-disclosure summary {
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .sd-pills {
    margin-top: var(--cui-space-xs);
  }

  .traits-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(195px, 1fr));
    gap: var(--cui-space-xs);
  }

  .trait-tile {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 0.55rem 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .trait-tile.boosted {
    border-color: color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-glass-border));
  }

  .trait-tile.penalized {
    border-color: color-mix(in srgb, var(--cui-danger) 32%, var(--cui-glass-border));
  }

  .trait-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .trait-name {
    font-size: 0.74rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .trait-controls {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .quick-score-btn {
    min-height: 26px;
    padding: 0 0.45rem;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 700;
    cursor: pointer;
  }

  .quick-score-btn.selected {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }

  .score-input {
    width: 4.5rem;
    min-height: 26px;
    padding: 0 0.4rem;
    margin-inline-start: auto;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
  }

  .thresholds-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--cui-space-sm);
    margin-top: 4px;
  }

  .advanced-json-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
  }

  .json-textarea {
    width: 100%;
    padding: var(--cui-space-xs);
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
  }

  .json-error {
    margin: 0;
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .json-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  .inline-alert {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, transparent);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .inline-alert :global(svg) {
    color: var(--cui-danger);
  }

  /* Authentic Sonarr/Radarr Modal Footer: Delete on Left, Cancel + Save on Right */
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
