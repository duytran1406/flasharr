<script lang="ts">
  /**
   * QualityProfileEditor — Cyber-Dark Elite quality profile & custom format scoring editor
   * for Flasharr's Embedded Radarr-lite & Sonarr-lite engine (KR5.1 & KR5.3).
   */
  import { Badge, Button } from '@media-set/core-ui';
  import type { BadgeVariant } from '@media-set/core-ui';
  import { ApiError } from '$lib/api/errors';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';

  export type MediaScope = 'movie' | 'series';
  export type CustomFormatKey =
    'viet_dub' | 'viet_sub' | 'dolby_vision' | 'hdr10_plus' | 'hdr' | 'av1' | 'hevc' | 'atmos';
  export type CustomWeights = Record<CustomFormatKey, number>;

  interface RungDefinition {
    id: string;
    label: string;
    tier: 'sd' | '720p' | '1080p' | '2160p';
    points: number;
  }

  interface CustomFormatDefinition {
    key: CustomFormatKey;
    label: string;
    category: string;
    recommendedBoost: number;
    badgeVariant: BadgeVariant;
    summary: string;
  }

  interface PresetTemplate {
    name: string;
    shortTag: string;
    badgeVariant: BadgeVariant;
    summary: string;
    rungs: string[];
    cutoff: string;
    upgradeAllowed: boolean;
    weights: CustomWeights;
  }

  interface ParsedProfileModel {
    id: number;
    name: string;
    rungs: string[];
    cutoff: string;
    upgradeAllowed: boolean;
    weights: CustomWeights;
    presetMatch: PresetTemplate | null;
  }

  interface RefusalBanner {
    profileId: number;
    profileName: string;
    message: string;
    inUse: boolean;
  }

  interface Props {
    profiles: QualityProfileDto[];
    mediaScope?: MediaScope;
    loading?: boolean;
    onSave: (profile: QualityProfileDto) => Promise<void> | void;
    onDelete: (id: number) => Promise<void> | void;
  }

  let { profiles, mediaScope = 'movie', loading = false, onSave, onDelete }: Props = $props();

  const RUNG_CATALOG: readonly RungDefinition[] = [
    { id: 'CAM', label: 'CAM', tier: 'sd', points: 10 },
    { id: 'TELESYNC', label: 'Telesync', tier: 'sd', points: 15 },
    { id: 'SDTV', label: 'SDTV', tier: 'sd', points: 20 },
    { id: 'DVD', label: 'DVD', tier: 'sd', points: 35 },
    { id: 'WEBRip-480p', label: 'WEBRip 480p', tier: 'sd', points: 40 },
    { id: 'WEB-DL-480p', label: 'WEB-DL 480p', tier: 'sd', points: 45 },
    { id: 'BluRay-480p', label: 'BluRay 480p', tier: 'sd', points: 55 },
    { id: 'HDTV-720p', label: 'HDTV 720p', tier: '720p', points: 75 },
    { id: 'WEBRip-720p', label: 'WEBRip 720p', tier: '720p', points: 95 },
    { id: 'WEB-DL-720p', label: 'WEB-DL 720p', tier: '720p', points: 100 },
    { id: 'BluRay-720p', label: 'BluRay 720p', tier: '720p', points: 110 },
    { id: 'HDTV-1080p', label: 'HDTV 1080p', tier: '1080p', points: 115 },
    { id: 'WEBRip-1080p', label: 'WEBRip 1080p', tier: '1080p', points: 125 },
    { id: 'WEB-DL-1080p', label: 'WEB-DL 1080p', tier: '1080p', points: 130 },
    { id: 'BluRay-1080p', label: 'BluRay 1080p', tier: '1080p', points: 140 },
    { id: 'Remux-1080p', label: 'Remux 1080p', tier: '1080p', points: 150 },
    { id: 'HDTV-2160p', label: 'HDTV 2160p', tier: '2160p', points: 155 },
    { id: 'WEBRip-2160p', label: 'WEBRip 2160p', tier: '2160p', points: 165 },
    { id: 'WEB-DL-2160p', label: 'WEB-DL 2160p', tier: '2160p', points: 170 },
    { id: 'BluRay-2160p', label: 'BluRay 2160p', tier: '2160p', points: 180 },
    { id: 'Remux-2160p', label: 'Remux 2160p', tier: '2160p', points: 195 },
  ];

  const PRIMARY_TIERS: readonly ('720p' | '1080p' | '2160p')[] = ['720p', '1080p', '2160p'];

  const CUSTOM_FORMATS: readonly CustomFormatDefinition[] = [
    {
      key: 'viet_dub',
      label: 'VietDub',
      category: 'Audio VI',
      recommendedBoost: 100,
      badgeVariant: 'vip',
      summary: 'Thuyet Minh / Long Tieng Vietnamese audio track',
    },
    {
      key: 'viet_sub',
      label: 'VietSub',
      category: 'Sub VI',
      recommendedBoost: 80,
      badgeVariant: 'language',
      summary: 'Phu De / Vietnamese subtitle track or release tag',
    },
    {
      key: 'dolby_vision',
      label: 'Dolby Vision',
      category: 'Dynamic HDR',
      recommendedBoost: 50,
      badgeVariant: 'dv',
      summary: 'Dolby Vision dynamic metadata layer (DV / DoVi)',
    },
    {
      key: 'hdr10_plus',
      label: 'HDR10+',
      category: 'Dynamic HDR',
      recommendedBoost: 35,
      badgeVariant: 'hdr',
      summary: 'SMPTE ST 2094-40 dynamic HDR10+ mastering',
    },
    {
      key: 'hdr',
      label: 'HDR',
      category: 'Static HDR',
      recommendedBoost: 30,
      badgeVariant: 'purple',
      summary: 'HDR10 PQ / HLG high dynamic range transfer',
    },
    {
      key: 'av1',
      label: 'AV1',
      category: 'Video Codec',
      recommendedBoost: 15,
      badgeVariant: 'primary',
      summary: 'Modern royalty-free 10-bit AV1 video encode',
    },
    {
      key: 'hevc',
      label: 'HEVC',
      category: 'Video Codec',
      recommendedBoost: 10,
      badgeVariant: 'info',
      summary: 'H.265 / x265 high-efficiency video stream',
    },
    {
      key: 'atmos',
      label: 'Atmos',
      category: 'Spatial Audio',
      recommendedBoost: 15,
      badgeVariant: 'success',
      summary: 'Dolby Atmos object audio (TrueHD / EAC3 JOC)',
    },
  ];

  const BUILTIN_PRESETS: readonly PresetTemplate[] = [
    {
      name: 'Standard 1080p',
      shortTag: '1080P PRESET',
      badgeVariant: 'primary',
      summary:
        'Balanced 720p/1080p ladder upgrading to BluRay-1080p with DV, HDR, and Atmos bonuses.',
      rungs: [
        'HDTV-720p',
        'WEBRip-720p',
        'WEB-DL-720p',
        'BluRay-720p',
        'HDTV-1080p',
        'WEBRip-1080p',
        'WEB-DL-1080p',
        'BluRay-1080p',
        'Remux-1080p',
      ],
      cutoff: 'BluRay-1080p',
      upgradeAllowed: true,
      weights: {
        viet_dub: 0,
        viet_sub: 0,
        dolby_vision: 50,
        hdr10_plus: 35,
        hdr: 30,
        av1: 10,
        hevc: 10,
        atmos: 15,
      },
    },
    {
      name: 'Ultra-HD 4K',
      shortTag: '4K UHD PRESET',
      badgeVariant: 'purple',
      summary:
        '1080p fallback into 2160p WEB-DL, BluRay, and Remux with Dolby Vision and AV1 priority.',
      rungs: [
        'WEBRip-1080p',
        'WEB-DL-1080p',
        'BluRay-1080p',
        'Remux-1080p',
        'HDTV-2160p',
        'WEBRip-2160p',
        'WEB-DL-2160p',
        'BluRay-2160p',
        'Remux-2160p',
      ],
      cutoff: 'BluRay-2160p',
      upgradeAllowed: true,
      weights: {
        viet_dub: 0,
        viet_sub: 0,
        dolby_vision: 50,
        hdr10_plus: 35,
        hdr: 30,
        av1: 15,
        hevc: 10,
        atmos: 15,
      },
    },
    {
      name: 'Vietnamese VIP Preferred',
      shortTag: 'VIET VIP PRESET',
      badgeVariant: 'vip',
      summary:
        'Fshare VIP & Vietnamese release priority (VietDub +100, VietSub +80, DV +50, HDR +30).',
      rungs: [
        'WEBRip-720p',
        'WEB-DL-720p',
        'BluRay-720p',
        'WEBRip-1080p',
        'WEB-DL-1080p',
        'BluRay-1080p',
        'Remux-1080p',
        'WEBRip-2160p',
        'WEB-DL-2160p',
        'BluRay-2160p',
        'Remux-2160p',
      ],
      cutoff: 'BluRay-2160p',
      upgradeAllowed: true,
      weights: {
        viet_dub: 100,
        viet_sub: 80,
        dolby_vision: 50,
        hdr10_plus: 35,
        hdr: 30,
        av1: 10,
        hevc: 10,
        atmos: 15,
      },
    },
  ];

  function zeroWeights(): CustomWeights {
    return {
      viet_dub: 0,
      viet_sub: 0,
      dolby_vision: 0,
      hdr10_plus: 0,
      hdr: 0,
      av1: 0,
      hevc: 0,
      atmos: 0,
    };
  }

  function normToken(raw: string): string {
    return raw
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]/g, '');
  }

  const RUNG_LOOKUP: Record<string, RungDefinition | undefined> = (() => {
    const map: Record<string, RungDefinition | undefined> = {};
    for (const r of RUNG_CATALOG) {
      map[normToken(r.id)] = r;
      map[normToken(r.label)] = r;
    }
    const aliases: readonly [string, string][] = [
      ['480p', 'WEB-DL-480p'],
      ['720p', 'WEB-DL-720p'],
      ['1080p', 'WEB-DL-1080p'],
      ['2160p', 'WEB-DL-2160p'],
      ['4k', 'WEB-DL-2160p'],
      ['uhd', 'WEB-DL-2160p'],
      ['bluray1080premux', 'Remux-1080p'],
      ['bluray2160premux', 'Remux-2160p'],
    ];
    for (const [alias, target] of aliases) {
      const found = RUNG_CATALOG.find((r) => r.id === target);
      if (found) map[alias] = found;
    }
    return map;
  })();

  const CF_KEY_ALIASES: Record<string, CustomFormatKey> = {
    viet_dub: 'viet_dub',
    vietdub: 'viet_dub',
    longtieng: 'viet_dub',
    thuyetminh: 'viet_dub',
    viet_sub: 'viet_sub',
    vietsub: 'viet_sub',
    phude: 'viet_sub',
    dolby_vision: 'dolby_vision',
    dolbyvision: 'dolby_vision',
    dv: 'dolby_vision',
    dovi: 'dolby_vision',
    hdr10_plus: 'hdr10_plus',
    hdr10plus: 'hdr10_plus',
    'hdr10+': 'hdr10_plus',
    hdr: 'hdr',
    hdr10: 'hdr',
    av1: 'av1',
    hevc: 'hevc',
    x265: 'hevc',
    h265: 'hevc',
    atmos: 'atmos',
    dolbyatmos: 'atmos',
  };

  function resolveCanonicalRung(raw: string): string | null {
    return RUNG_LOOKUP[normToken(raw)]?.id ?? null;
  }

  function findPresetByName(name: string): PresetTemplate | null {
    const clean = name.trim().toLowerCase();
    return BUILTIN_PRESETS.find((p) => p.name.toLowerCase() === clean) ?? null;
  }

  function parseProfileDto(dto: QualityProfileDto): ParsedProfileModel {
    const presetMatch = findPresetByName(dto.name);
    const rungs: string[] = [];
    let explicitMeta = false;
    let parsedCutoff: string | null = null;
    let parsedUpgrade: boolean | null = null;
    const explicitWeights = zeroWeights();

    for (const rawItem of dto.items) {
      const trimmed = rawItem.trim();
      if (!trimmed) continue;
      if (trimmed.startsWith('@cutoff:')) {
        explicitMeta = true;
        const target = trimmed.slice('@cutoff:'.length).trim();
        parsedCutoff = resolveCanonicalRung(target) ?? target;
        continue;
      }
      if (trimmed.startsWith('@upgrade:')) {
        explicitMeta = true;
        const flag = trimmed.slice('@upgrade:'.length).trim().toLowerCase();
        parsedUpgrade = flag !== '0' && flag !== 'false' && flag !== 'off';
        continue;
      }
      if (trimmed.startsWith('@cf:')) {
        explicitMeta = true;
        const payload = trimmed.slice('@cf:'.length).trim();
        if (payload === 'none') continue;
        const eqIdx = payload.indexOf('=');
        if (eqIdx > 0) {
          const rawKey = payload.slice(0, eqIdx).trim().toLowerCase();
          const rawVal = Number.parseInt(payload.slice(eqIdx + 1).trim(), 10);
          const cfKey = CF_KEY_ALIASES[rawKey] ?? CF_KEY_ALIASES[normToken(rawKey)];
          if (cfKey && Number.isFinite(rawVal)) explicitWeights[cfKey] = rawVal;
        }
        continue;
      }
      const canonicalRung = resolveCanonicalRung(trimmed);
      if (canonicalRung) {
        if (!rungs.includes(canonicalRung)) rungs.push(canonicalRung);
        continue;
      }
      const [cfLabelPart, cfScorePart] = trimmed.split(/[:=]/);
      const plainCfKey =
        CF_KEY_ALIASES[cfLabelPart.trim().toLowerCase()] ?? CF_KEY_ALIASES[normToken(cfLabelPart)];
      if (plainCfKey) {
        explicitMeta = true;
        const def = CUSTOM_FORMATS.find((c) => c.key === plainCfKey)!;
        const parsedScore = cfScorePart ? Number.parseInt(cfScorePart.trim(), 10) : Number.NaN;
        explicitWeights[plainCfKey] = Number.isFinite(parsedScore)
          ? parsedScore
          : def.recommendedBoost;
      }
    }

    const effectiveRungs =
      rungs.length > 0
        ? rungs
        : presetMatch
          ? [...presetMatch.rungs]
          : [...BUILTIN_PRESETS[0].rungs];
    const defaultCutoff =
      presetMatch && effectiveRungs.includes(presetMatch.cutoff)
        ? presetMatch.cutoff
        : (effectiveRungs[effectiveRungs.length - 1] ?? 'WEB-DL-1080p');
    const cutoff =
      parsedCutoff && effectiveRungs.includes(parsedCutoff) ? parsedCutoff : defaultCutoff;
    const upgradeAllowed =
      parsedUpgrade !== null ? parsedUpgrade : presetMatch ? presetMatch.upgradeAllowed : true;
    const weights = explicitMeta
      ? explicitWeights
      : presetMatch
        ? { ...presetMatch.weights }
        : { ...BUILTIN_PRESETS[0].weights };

    return {
      id: dto.id,
      name: dto.name,
      rungs: effectiveRungs,
      cutoff,
      upgradeAllowed,
      weights,
      presetMatch,
    };
  }

  function encodeProfileItems(
    rungs: string[],
    cutoff: string,
    upgradeAllowed: boolean,
    weights: CustomWeights,
  ): string[] {
    const validCutoff = rungs.includes(cutoff) ? cutoff : rungs[rungs.length - 1];
    const cfTokens = CUSTOM_FORMATS.filter((cf) => weights[cf.key] !== 0).map(
      (cf) => `@cf:${cf.key}=${Math.trunc(weights[cf.key])}`,
    );
    const metaTokens = [
      `@cutoff:${validCutoff}`,
      `@upgrade:${upgradeAllowed ? '1' : '0'}`,
      ...(cfTokens.length > 0 ? cfTokens : ['@cf:none']),
    ];
    return [...metaTokens, ...rungs];
  }

  function formatSignedScore(score: number): string {
    return score > 0 ? `+${score}` : `${score}`;
  }

  function rungDefinition(id: string): RungDefinition | undefined {
    return RUNG_CATALOG.find((r) => r.id === id);
  }

  function extractErrorMessage(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message;
    if (err instanceof Error && err.message.trim()) return err.message;
    return fallback;
  }

  function isInUseDeletionError(msg: string): boolean {
    const lower = msg.toLowerCase();
    return (
      lower.includes('used by') ||
      lower.includes('in use') ||
      lower.includes('cannot be deleted') ||
      lower.includes('referenced')
    );
  }

  let editorOpen = $state(false);
  let editingId = $state<number>(0);
  let draftName = $state('');
  let draftRungs = $state<string[]>([...BUILTIN_PRESETS[0].rungs]);
  let draftCutoff = $state<string>(BUILTIN_PRESETS[0].cutoff);
  let draftUpgradeAllowed = $state(true);
  let draftWeights = $state<CustomWeights>({ ...BUILTIN_PRESETS[0].weights });

  let saving = $state(false);
  let deletingId = $state<number | null>(null);
  let formError = $state('');
  let refusalBanner = $state<RefusalBanner | null>(null);

  const parsedProfiles = $derived(profiles.map(parseProfileDto));
  const maxCustomScore = $derived.by(() => {
    const dvMax = Math.max(0, draftWeights.dolby_vision, draftWeights.hdr10_plus, draftWeights.hdr);
    const codecMax = Math.max(0, draftWeights.av1, draftWeights.hevc);
    return (
      Math.max(0, draftWeights.viet_dub) +
      Math.max(0, draftWeights.viet_sub) +
      dvMax +
      codecMax +
      Math.max(0, draftWeights.atmos)
    );
  });
  const sdRungsInDraft = $derived(
    RUNG_CATALOG.filter((r) => r.tier === 'sd' && draftRungs.includes(r.id)),
  );

  function ensureValidDraftCutoff(): void {
    if (draftRungs.length === 0) {
      draftCutoff = '';
      return;
    }
    if (!draftRungs.includes(draftCutoff)) {
      draftCutoff = draftRungs[draftRungs.length - 1];
    }
  }

  function startNewFromPreset(preset: PresetTemplate = BUILTIN_PRESETS[0]): void {
    const nameCollision = profiles.some(
      (p) => p.name.trim().toLowerCase() === preset.name.toLowerCase(),
    );
    editingId = 0;
    draftName = nameCollision ? `${preset.name} Custom` : preset.name;
    draftRungs = [...preset.rungs];
    draftCutoff = preset.cutoff;
    draftUpgradeAllowed = preset.upgradeAllowed;
    draftWeights = { ...preset.weights };
    formError = '';
    editorOpen = true;
  }

  function applyPresetToDraft(preset: PresetTemplate): void {
    if (
      editingId === 0 &&
      (!draftName.trim() || BUILTIN_PRESETS.some((p) => draftName.startsWith(p.name)))
    ) {
      const collision = profiles.some(
        (p) => p.name.trim().toLowerCase() === preset.name.toLowerCase(),
      );
      draftName = collision ? `${preset.name} Custom` : preset.name;
    }
    draftRungs = [...preset.rungs];
    draftCutoff = preset.cutoff;
    draftUpgradeAllowed = preset.upgradeAllowed;
    draftWeights = { ...preset.weights };
    formError = '';
  }

  function startEdit(model: ParsedProfileModel): void {
    editingId = model.id;
    draftName = model.name;
    draftRungs = [...model.rungs];
    draftCutoff = model.cutoff;
    draftUpgradeAllowed = model.upgradeAllowed;
    draftWeights = { ...model.weights };
    formError = '';
    editorOpen = true;
  }

  function closeEditor(): void {
    editorOpen = false;
    editingId = 0;
    formError = '';
  }

  function toggleRung(rungId: string): void {
    if (draftRungs.includes(rungId)) {
      draftRungs = draftRungs.filter((id) => id !== rungId);
    } else {
      const targetPts = rungDefinition(rungId)?.points ?? 100;
      const insertAt = draftRungs.findIndex(
        (existing) => (rungDefinition(existing)?.points ?? 0) > targetPts,
      );
      if (insertAt === -1) {
        draftRungs = [...draftRungs, rungId];
      } else {
        const copy = [...draftRungs];
        copy.splice(insertAt, 0, rungId);
        draftRungs = copy;
      }
    }
    ensureValidDraftCutoff();
  }

  function toggleTierGroup(tier: '720p' | '1080p' | '2160p'): void {
    const tierIds = RUNG_CATALOG.filter((r) => r.tier === tier).map((r) => r.id);
    const allSelected = tierIds.every((id) => draftRungs.includes(id));
    if (allSelected) {
      draftRungs = draftRungs.filter((id) => !tierIds.includes(id));
    } else {
      for (const id of tierIds) {
        if (!draftRungs.includes(id)) toggleRung(id);
      }
    }
    ensureValidDraftCutoff();
  }

  function moveRung(index: number, delta: -1 | 1): void {
    const nextIndex = index + delta;
    if (nextIndex < 0 || nextIndex >= draftRungs.length) return;
    const copy = [...draftRungs];
    const [moved] = copy.splice(index, 1);
    copy.splice(nextIndex, 0, moved);
    draftRungs = copy;
  }

  function setWeight(key: CustomFormatKey, value: number): void {
    const clamped = Math.max(-500, Math.min(500, Number.isFinite(value) ? Math.trunc(value) : 0));
    draftWeights = { ...draftWeights, [key]: clamped };
  }

  async function handleSubmit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    formError = '';
    const trimmedName = draftName.trim();
    if (!trimmedName) {
      formError = 'Profile name is required. Enter a descriptive profile name before saving.';
      return;
    }
    if (draftRungs.length === 0) {
      formError = 'At least one quality rung must be enabled in the profile ladder.';
      return;
    }
    const duplicate = profiles.find(
      (p) => p.id !== editingId && p.name.trim().toLowerCase() === trimmedName.toLowerCase(),
    );
    if (duplicate) {
      formError = `A quality profile named "${trimmedName}" already exists. Choose a distinct name or edit the existing profile.`;
      return;
    }

    const cutoffToSave = draftRungs.includes(draftCutoff)
      ? draftCutoff
      : draftRungs[draftRungs.length - 1];
    const payload: QualityProfileDto = {
      id: editingId,
      name: trimmedName,
      items: encodeProfileItems(draftRungs, cutoffToSave, draftUpgradeAllowed, draftWeights),
    };

    saving = true;
    try {
      await onSave(payload);
      closeEditor();
    } catch (err) {
      formError = extractErrorMessage(
        err,
        'Could not save quality profile. Verify the profile settings and try again.',
      );
    } finally {
      saving = false;
    }
  }

  async function handleDelete(model: ParsedProfileModel): Promise<void> {
    refusalBanner = null;
    deletingId = model.id;
    try {
      await onDelete(model.id);
      if (editorOpen && editingId === model.id) closeEditor();
    } catch (err) {
      const message = extractErrorMessage(
        err,
        `Could not delete quality profile "${model.name}". Retry or check library references.`,
      );
      refusalBanner = {
        profileId: model.id,
        profileName: model.name,
        message,
        inUse: isInUseDeletionError(message),
      };
    } finally {
      deletingId = null;
    }
  }
</script>

<section class="qp-card" aria-labelledby="qp-heading">
  <div class="qp-halftone" aria-hidden="true"></div>

  <header class="qp-header">
    <div class="qp-title-wrap">
      <div class="qp-title-row">
        <span class="material-icons qp-icon" aria-hidden="true">auto_awesome_motion</span>
        <h2 id="qp-heading">Quality Profiles &amp; Custom Format Scoring</h2>
        <Badge
          variant="primary"
          size="xs"
          text={`${profiles.length} ${profiles.length === 1 ? 'PROFILE' : 'PROFILES'}`}
        />
      </div>
      <p class="qp-subtitle">
        Single best edition judge for {mediaScope === 'movie'
          ? 'Movies (Radarr-Lite)'
          : 'TV Series (Sonarr-Lite)'} — ranks source tier, ordered quality rungs, cutoff target, and
        Vietnamese / HDR / codec weights.
      </p>
    </div>

    <div class="qp-header-actions">
      <Button
        variant="primary"
        size="sm"
        icon="add"
        disabled={saving}
        onclick={() => startNewFromPreset(BUILTIN_PRESETS[0])}
      >
        NEW PROFILE
      </Button>
    </div>
  </header>

  <div class="preset-strip" role="group" aria-label="Built-in quality profile presets">
    {#each BUILTIN_PRESETS as preset (preset.name)}
      {@const installed = parsedProfiles.find((p) => p.presetMatch?.name === preset.name)}
      <div class="preset-tile" class:installed={!!installed}>
        <div class="preset-tile-top">
          <Badge variant={preset.badgeVariant} size="xs" text={preset.shortTag} />
          <span class="preset-cutoff-tag">CUTOFF · {preset.cutoff}</span>
        </div>
        <strong class="preset-name">{preset.name}</strong>
        <p class="preset-desc">{preset.summary}</p>
        <div class="preset-tile-actions">
          {#if installed}
            <button type="button" class="tactical-chip-btn" onclick={() => startEdit(installed)}>
              <span class="material-icons" aria-hidden="true">tune</span>Configure Seeded
            </button>
          {:else}
            <button
              type="button"
              class="tactical-chip-btn primary"
              onclick={() => startNewFromPreset(preset)}
            >
              <span class="material-icons" aria-hidden="true">playlist_add</span>Create from Preset
            </button>
          {/if}
        </div>
      </div>
    {/each}
  </div>

  {#if refusalBanner}
    <div class="refusal-alert" role="alert" data-testid="profile-delete-error">
      <div class="refusal-main">
        <span class="material-icons refusal-icon" aria-hidden="true">
          {refusalBanner.inUse ? 'lock_person' : 'error_outline'}
        </span>
        <div class="refusal-copy">
          <strong class="refusal-title">
            {refusalBanner.inUse
              ? `Deletion refused — "${refusalBanner.profileName}" is actively assigned`
              : `Could not delete "${refusalBanner.profileName}"`}
          </strong>
          <p class="refusal-message">{refusalBanner.message}</p>
          <p class="refusal-fix">
            {refusalBanner.inUse
              ? 'Next step: Open Library and reassign titles using this quality profile to another profile before deleting it.'
              : 'Next step: Verify server connectivity and profile references, then try again.'}
          </p>
        </div>
      </div>
      <button
        type="button"
        class="tactical-chip-btn"
        aria-label="Dismiss profile deletion error"
        onclick={() => (refusalBanner = null)}
      >
        Dismiss
      </button>
    </div>
  {/if}

  {#if editorOpen}
    <form class="editor-panel" onsubmit={handleSubmit} aria-label="Quality profile editor">
      <div class="editor-head">
        <div class="editor-head-title">
          <span class="material-icons" aria-hidden="true"
            >{editingId === 0 ? 'add_circle_outline' : 'edit_note'}</span
          >
          <h3>
            {editingId === 0
              ? 'Create Quality Profile'
              : `Edit Profile · ${draftName || `#${editingId}`}`}
          </h3>
        </div>
        <div class="preset-loader-row">
          <span class="mono-caption">LOAD TEMPLATE:</span>
          {#each BUILTIN_PRESETS as preset (preset.name)}
            <button type="button" class="preset-pill" onclick={() => applyPresetToDraft(preset)}
              >{preset.name}</button
            >
          {/each}
        </div>
      </div>

      <div class="editor-top-grid">
        <label class="field-block" for="qp-name-input">
          <span class="field-label">PROFILE NAME</span>
          <input
            id="qp-name-input"
            class="cyber-input"
            type="text"
            bind:value={draftName}
            placeholder="e.g. Vietnamese VIP 4K HDR"
            autocomplete="off"
            required
          />
        </label>

        <label class="field-block" for="qp-cutoff-select">
          <span class="field-label">CUTOFF QUALITY TARGET</span>
          <select
            id="qp-cutoff-select"
            class="cyber-select"
            bind:value={draftCutoff}
            disabled={draftRungs.length === 0}
          >
            {#if draftRungs.length === 0}
              <option value="">Enable at least one rung below</option>
            {:else}
              {#each draftRungs as rungId (rungId)}
                {@const def = rungDefinition(rungId)}
                <option value={rungId}>{rungId}{def ? ` (${def.points} pts)` : ''}</option>
              {/each}
            {/if}
          </select>
        </label>

        <div class="field-block">
          <span class="field-label" id="qp-upgrade-label">UPGRADE AUTOMATION</span>
          <button
            type="button"
            role="switch"
            aria-checked={draftUpgradeAllowed}
            aria-labelledby="qp-upgrade-label"
            class="upgrade-switch"
            class:enabled={draftUpgradeAllowed}
            onclick={() => (draftUpgradeAllowed = !draftUpgradeAllowed)}
          >
            <span class="switch-track" aria-hidden="true"><span class="switch-thumb"></span></span>
            <span class="switch-copy">
              <strong
                >{draftUpgradeAllowed ? 'Auto-Upgrade Enabled' : 'Hold First Valid Match'}</strong
              >
              <span
                >{draftUpgradeAllowed
                  ? 'Replaces existing file safely until cutoff & higher custom score'
                  : 'Stops searching after first allowed file is imported'}</span
              >
            </span>
          </button>
        </div>
      </div>

      <div class="editor-columns">
        <div class="sub-box">
          <div class="sub-box-head">
            <h4>Allowed Quality Rungs (720p / 1080p / 2160p)</h4>
            <span class="mono-caption">{draftRungs.length} ENABLED</span>
          </div>

          <div class="tier-groups">
            {#each PRIMARY_TIERS as tier (tier)}
              {@const tierRungs = RUNG_CATALOG.filter((r) => r.tier === tier)}
              {@const allOn = tierRungs.every((r) => draftRungs.includes(r.id))}
              <div class="tier-block">
                <div class="tier-head">
                  <span class="tier-title">{tier.toUpperCase()}</span>
                  <button
                    type="button"
                    class="tier-toggle-btn"
                    onclick={() => toggleTierGroup(tier)}
                  >
                    {allOn ? 'Clear Tier' : 'Enable All'}
                  </button>
                </div>
                <div class="rung-toggle-grid">
                  {#each tierRungs as rung (rung.id)}
                    {@const active = draftRungs.includes(rung.id)}
                    <button
                      type="button"
                      class="rung-toggle"
                      class:active
                      class:is-cutoff={active && draftCutoff === rung.id}
                      aria-pressed={active}
                      onclick={() => toggleRung(rung.id)}
                    >
                      <span class="rung-check material-icons" aria-hidden="true"
                        >{active ? 'check_box' : 'check_box_outline_blank'}</span
                      >
                      <span class="rung-name">{rung.id}</span>
                      <span class="rung-pts">{rung.points}p</span>
                    </button>
                  {/each}
                </div>
              </div>
            {/each}

            {#if sdRungsInDraft.length > 0}
              <div class="tier-block">
                <div class="tier-head"><span class="tier-title">LEGACY SD</span></div>
                <div class="rung-toggle-grid">
                  {#each sdRungsInDraft as rung (rung.id)}
                    <button
                      type="button"
                      class="rung-toggle active"
                      aria-pressed="true"
                      onclick={() => toggleRung(rung.id)}
                    >
                      <span class="rung-check material-icons" aria-hidden="true">check_box</span>
                      <span class="rung-name">{rung.id}</span>
                      <span class="rung-pts">{rung.points}p</span>
                    </button>
                  {/each}
                </div>
              </div>
            {/if}
          </div>
        </div>

        <div class="sub-box">
          <div class="sub-box-head">
            <h4>Ordered Preference Ladder (Lowest → Highest)</h4>
            <span class="mono-caption">CUTOFF: {draftCutoff || 'NONE'}</span>
          </div>

          {#if draftRungs.length === 0}
            <p class="empty-ladder">
              No quality rungs selected. Enable at least one 720p, 1080p, or 2160p rung on the left.
            </p>
          {:else}
            <ol class="ordered-ladder" aria-label="Ordered allowed quality rungs">
              {#each draftRungs as rungId, idx (rungId)}
                {@const isCutoff = draftCutoff === rungId}
                <li class="ladder-row" class:cutoff={isCutoff}>
                  <span class="ladder-rank">{String(idx + 1).padStart(2, '0')}</span>
                  <span class="ladder-name">{rungId}</span>
                  {#if isCutoff}
                    <Badge variant="vip" size="xs" text="CUTOFF" />
                  {:else}
                    <button
                      type="button"
                      class="set-cutoff-btn"
                      onclick={() => (draftCutoff = rungId)}>Set Cutoff</button
                    >
                  {/if}
                  <div class="ladder-move-btns">
                    <button
                      type="button"
                      class="icon-step-btn"
                      aria-label={`Move ${rungId} lower in priority`}
                      disabled={idx === 0}
                      onclick={() => moveRung(idx, -1)}
                    >
                      <span class="material-icons" aria-hidden="true">arrow_upward</span>
                    </button>
                    <button
                      type="button"
                      class="icon-step-btn"
                      aria-label={`Move ${rungId} higher in priority`}
                      disabled={idx === draftRungs.length - 1}
                      onclick={() => moveRung(idx, 1)}
                    >
                      <span class="material-icons" aria-hidden="true">arrow_downward</span>
                    </button>
                  </div>
                </li>
              {/each}
            </ol>
          {/if}
        </div>
      </div>

      <div class="sub-box">
        <div class="sub-box-head">
          <h4>Custom Format Weights (VietDub / VietSub / HDR / Codecs / Atmos)</h4>
          <span class="mono-caption">MAX BONUS · +{maxCustomScore} PTS</span>
        </div>

        <div class="cf-grid">
          {#each CUSTOM_FORMATS as cf (cf.key)}
            {@const weight = draftWeights[cf.key]}
            <div class="cf-item" class:positive={weight > 0} class:negative={weight < 0}>
              <div class="cf-item-head">
                <div class="cf-label-group">
                  <Badge variant={cf.badgeVariant} size="xs" text={cf.label} />
                  <span class="cf-category">{cf.category}</span>
                </div>
                <span class="cf-score-readout"
                  >{weight === 0 ? '0 pts' : `${formatSignedScore(weight)} pts`}</span
                >
              </div>
              <p class="cf-summary">{cf.summary}</p>
              <div class="cf-controls">
                <div class="cf-quick-btns" role="group" aria-label={`${cf.label} quick weight`}>
                  <button
                    type="button"
                    class="cf-quick-btn"
                    class:selected={weight === cf.recommendedBoost}
                    onclick={() => setWeight(cf.key, cf.recommendedBoost)}
                  >
                    +{cf.recommendedBoost}
                  </button>
                  <button
                    type="button"
                    class="cf-quick-btn"
                    class:selected={weight === 0}
                    onclick={() => setWeight(cf.key, 0)}>0</button
                  >
                  <button
                    type="button"
                    class="cf-quick-btn penalty"
                    class:selected={weight === -100}
                    onclick={() => setWeight(cf.key, -100)}>-100</button
                  >
                </div>
                <input
                  type="number"
                  class="cf-number-input"
                  aria-label={`${cf.label} custom score points`}
                  min="-500"
                  max="500"
                  step="5"
                  value={weight}
                  oninput={(e) =>
                    setWeight(
                      cf.key,
                      Number.parseInt((e.currentTarget as HTMLInputElement).value, 10) || 0,
                    )}
                />
              </div>
            </div>
          {/each}
        </div>
      </div>

      {#if formError}
        <div class="form-error-box" role="alert">
          <span class="material-icons" aria-hidden="true">warning_amber</span>
          <span>{formError}</span>
        </div>
      {/if}

      <div class="editor-footer">
        <Button variant="ghost" size="sm" icon="close" disabled={saving} onclick={closeEditor}
          >CANCEL</Button
        >
        <Button
          type="submit"
          variant="primary"
          size="sm"
          icon="save"
          loading={saving}
          disabled={saving}
        >
          {editingId === 0 ? 'CREATE QUALITY PROFILE' : 'SAVE PROFILE CHANGES'}
        </Button>
      </div>
    </form>
  {/if}

  {#if loading && parsedProfiles.length === 0}
    <div class="skeleton-list" aria-live="polite" aria-busy="true">
      <div class="skeleton-card skeleton-shimmer"></div>
      <div class="skeleton-card skeleton-shimmer"></div>
    </div>
  {:else if parsedProfiles.length === 0}
    <div class="empty-state">
      <span class="material-icons" aria-hidden="true">layers_clear</span>
      <div>
        <strong>No quality profiles configured yet</strong>
        <p>
          Select one of the built-in presets above or create a custom profile to define quality
          cutoffs and Vietnamese / HDR preferences.
        </p>
      </div>
    </div>
  {:else}
    <ul class="profile-list" aria-label="Configured quality profiles">
      {#each parsedProfiles as profile (profile.id)}
        {@const activeFormats = CUSTOM_FORMATS.filter((cf) => profile.weights[cf.key] !== 0)}
        <li
          class="profile-card"
          class:editing={editorOpen && editingId === profile.id}
          data-testid={`quality-profile-${profile.id}`}
        >
          <div class="profile-card-top">
            <div class="profile-identity">
              <h3 class="profile-name">{profile.name}</h3>
              {#if profile.presetMatch}
                <Badge
                  variant={profile.presetMatch.badgeVariant}
                  size="xs"
                  text={profile.presetMatch.shortTag}
                />
              {:else}
                <Badge variant="default" size="xs" text="CUSTOM" />
              {/if}
              {#if profile.upgradeAllowed}
                <Badge variant="success" size="xs" text={`UPGRADE → ${profile.cutoff}`} />
              {:else}
                <Badge variant="grey" size="xs" text={`CUTOFF · ${profile.cutoff} (NO UPGRADE)`} />
              {/if}
            </div>

            <div class="profile-actions">
              <button type="button" class="tactical-chip-btn" onclick={() => startEdit(profile)}>
                <span class="material-icons" aria-hidden="true">edit</span>Edit
              </button>
              <button
                type="button"
                class="tactical-chip-btn danger"
                disabled={deletingId === profile.id}
                aria-busy={deletingId === profile.id || undefined}
                onclick={() => void handleDelete(profile)}
              >
                <span class="material-icons" aria-hidden="true">delete_outline</span>
                {deletingId === profile.id ? 'Deleting…' : 'Delete'}
              </button>
            </div>
          </div>

          <div class="profile-ladder-row" aria-label="Allowed quality rungs">
            <span class="row-tag">RUNGS ({profile.rungs.length})</span>
            <div class="rung-pills">
              {#each profile.rungs as rungId (rungId)}
                {@const isCutoff = rungId === profile.cutoff}
                <span
                  class="rung-pill"
                  class:cutoff={isCutoff}
                  title={isCutoff ? 'Cutoff target quality' : undefined}
                >
                  {rungId}{#if isCutoff}<span class="cutoff-star" aria-label="Cutoff">★</span>{/if}
                </span>
              {/each}
            </div>
          </div>

          <div class="profile-cf-row" aria-label="Custom format score weights">
            <span class="row-tag">FORMATS</span>
            {#if activeFormats.length === 0}
              <span class="neutral-formats"
                >Base quality ladder only (all custom format weights at 0)</span
              >
            {:else}
              <div class="cf-badges">
                {#each activeFormats as cf (cf.key)}
                  {@const score = profile.weights[cf.key]}
                  <Badge
                    variant={score < 0 ? 'danger' : cf.badgeVariant}
                    size="xs"
                    text={`${cf.label} ${formatSignedScore(score)}`}
                  />
                {/each}
              </div>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .qp-card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }
  .qp-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.028;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 65%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 65%);
  }
  .qp-card > :not(.qp-halftone) {
    position: relative;
    z-index: var(--cui-z-base);
  }
  .qp-header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    padding-bottom: var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .qp-title-wrap {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
    flex: 1;
  }
  .qp-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .qp-icon {
    color: var(--cui-primary);
    font-size: 1.25rem;
  }
  .qp-title-row h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .qp-subtitle {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.45;
    max-width: 72ch;
  }
  .qp-header-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .preset-strip {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--cui-space-sm);
  }
  .preset-tile {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-surface-2) 85%, transparent);
    border: 1px solid var(--cui-glass-border);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .preset-tile.installed {
    border-color: color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-2));
  }
  .preset-tile:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
  }
  .preset-tile-top,
  .tier-head,
  .cf-item-head,
  .cf-controls {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }
  .preset-cutoff-tag,
  .mono-caption,
  .field-label,
  .row-tag {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }
  .preset-name,
  .profile-name {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }
  .preset-desc {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    flex: 1;
  }
  .preset-tile-actions {
    display: flex;
    margin-top: var(--cui-space-xxs);
  }
  .refusal-alert {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-danger) 9%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
  }
  .refusal-main {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    flex: 1;
    min-width: 240px;
  }
  .refusal-icon {
    color: var(--cui-danger);
    font-size: 1.35rem;
    flex-shrink: 0;
  }
  .refusal-copy {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }
  .refusal-title {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
  }
  .refusal-message {
    margin: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }
  .refusal-fix {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .editor-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md);
    background: var(--cui-surface-1);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    box-shadow: var(--cui-glow-primary);
  }
  .editor-head,
  .sub-box-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding-bottom: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .editor-head-title {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    color: var(--cui-primary);
  }
  .editor-head-title h3,
  .sub-box-head h4 {
    margin: 0;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }
  .preset-loader-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xxs);
  }
  .preset-pill {
    min-height: 34px;
    padding: 0.25rem 0.65rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .preset-pill:hover {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: var(--cui-surface-focus);
  }
  .editor-top-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--cui-space-md);
  }
  .field-block {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .cyber-input,
  .cyber-select {
    width: 100%;
    min-height: var(--cui-touch-min);
    padding: 0.55rem 0.75rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
  }
  .cyber-select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }
  .cyber-input:focus-visible,
  .cyber-select:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-primary);
  }
  .upgrade-switch {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-height: var(--cui-touch-min);
    padding: 0.45rem 0.7rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    text-align: left;
    cursor: pointer;
  }
  .upgrade-switch.enabled {
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 7%, var(--cui-surface-2));
  }
  .switch-track {
    position: relative;
    width: 38px;
    height: 20px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }
  .switch-thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 14px;
    height: 14px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-text-tertiary);
    transition:
      transform var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .upgrade-switch.enabled .switch-thumb {
    transform: translateX(18px);
    background: var(--cui-secondary);
  }
  .switch-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .switch-copy strong {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }
  .switch-copy span {
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
    line-height: 1.3;
  }
  .editor-columns {
    display: grid;
    grid-template-columns: 1.15fr 0.85fr;
    gap: var(--cui-space-md);
  }
  .sub-box {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }
  .tier-groups,
  .tier-block {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .tier-title {
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-weight: 800;
    letter-spacing: 0.1em;
    color: var(--cui-primary);
  }
  .tier-toggle-btn,
  .set-cutoff-btn {
    min-height: 28px;
    padding: 0.15rem 0.5rem;
    border: 1px solid var(--cui-glass-border);
    background: transparent;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    cursor: pointer;
  }
  .tier-toggle-btn:hover {
    color: var(--cui-primary);
    border-color: var(--cui-primary);
  }
  .set-cutoff-btn:hover {
    color: var(--cui-gold);
    border-color: var(--cui-gold);
  }
  .rung-toggle-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .rung-toggle {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 36px;
    padding: 0.25rem 0.55rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    cursor: pointer;
  }
  .rung-toggle.active {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 11%, var(--cui-surface-1));
    color: var(--cui-text-primary);
  }
  .rung-toggle.is-cutoff {
    border-color: var(--cui-gold);
    background: color-mix(in srgb, var(--cui-gold) 12%, var(--cui-surface-1));
  }
  .rung-check {
    font-size: 0.95rem;
    color: var(--cui-primary);
  }
  .rung-toggle:not(.active) .rung-check {
    color: var(--cui-text-tertiary);
  }
  .rung-pts {
    color: var(--cui-text-tertiary);
    font-size: 0.65rem;
    font-variant-numeric: tabular-nums;
  }
  .empty-ladder {
    margin: 0;
    padding: var(--cui-space-md);
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    text-align: center;
  }
  .ordered-ladder {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 310px;
    overflow-y: auto;
  }
  .ladder-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 0.3rem 0.55rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .ladder-row.cutoff {
    border-color: color-mix(in srgb, var(--cui-gold) 55%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 8%, var(--cui-surface-1));
  }
  .ladder-rank {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }
  .ladder-name {
    flex: 1;
    font-family: var(--cui-font-mono);
    font-size: 0.76rem;
    color: var(--cui-text-primary);
  }
  .ladder-move-btns,
  .cf-quick-btns {
    display: flex;
    gap: 4px;
  }
  .icon-step-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }
  .icon-step-btn .material-icons {
    font-size: 0.9rem;
  }
  .icon-step-btn:hover:not(:disabled) {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }
  .icon-step-btn:disabled {
    opacity: 0.3;
    cursor: not-allowed;
  }
  .cf-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(215px, 1fr));
    gap: var(--cui-space-xs);
  }
  .cf-item {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 0.6rem 0.7rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .cf-item.positive {
    border-color: color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-1));
  }
  .cf-item.negative {
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 5%, var(--cui-surface-1));
  }
  .cf-label-group {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .cf-category {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
  }
  .cf-score-readout {
    font-family: var(--cui-font-mono);
    font-size: 0.74rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    font-variant-numeric: tabular-nums;
  }
  .cf-item.positive .cf-score-readout {
    color: var(--cui-secondary);
  }
  .cf-item.negative .cf-score-readout {
    color: var(--cui-danger);
  }
  .cf-summary {
    margin: 0;
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
    line-height: 1.35;
  }
  .cf-controls {
    margin-top: auto;
  }
  .cf-quick-btn {
    min-height: 30px;
    padding: 0.15rem 0.45rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }
  .cf-quick-btn.selected {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-2));
    color: var(--cui-primary);
  }
  .cf-quick-btn.penalty.selected {
    border-color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 15%, var(--cui-surface-2));
    color: var(--cui-danger);
  }
  .cf-number-input {
    width: 72px;
    min-height: 32px;
    padding: 0.2rem 0.4rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.74rem;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .form-error-box {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-danger) 9%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }
  .editor-footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }
  .profile-list,
  .skeleton-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }
  .profile-card {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-md);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .profile-card:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
  }
  .profile-card.editing {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-1));
  }
  .profile-card-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }
  .profile-identity,
  .profile-actions,
  .profile-ladder-row,
  .profile-cf-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .tactical-chip-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: var(--cui-touch-min);
    padding: 0.35rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .tactical-chip-btn .material-icons {
    font-size: 0.98rem;
  }
  .tactical-chip-btn:hover:not(:disabled) {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: var(--cui-surface-focus);
  }
  .tactical-chip-btn.primary {
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    color: var(--cui-primary);
  }
  .tactical-chip-btn.danger {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 30%, var(--cui-glass-border));
  }
  .tactical-chip-btn.danger:hover:not(:disabled) {
    border-color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 12%, var(--cui-surface-2));
    color: var(--cui-text-primary);
  }
  .tactical-chip-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .row-tag {
    min-width: 78px;
  }
  .rung-pills,
  .cf-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    flex: 1;
  }
  .rung-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 7px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
  }
  .rung-pill.cutoff {
    border-color: color-mix(in srgb, var(--cui-gold) 55%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 12%, var(--cui-surface-2));
    color: var(--cui-gold);
    font-weight: 700;
  }
  .cutoff-star {
    font-size: 0.66rem;
  }
  .neutral-formats {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .empty-state {
    display: flex;
    align-items: center;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
    border: 1px dashed var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
  }
  .empty-state .material-icons {
    font-size: 1.75rem;
    color: var(--cui-primary);
  }
  .empty-state strong {
    display: block;
    color: var(--cui-text-primary);
    margin-bottom: 4px;
  }
  .empty-state p {
    margin: 0;
    font-size: var(--cui-text-xs);
  }
  .skeleton-card {
    height: 112px;
    border: 1px solid var(--cui-glass-border);
  }
  @media (max-width: 960px) {
    .editor-columns {
      grid-template-columns: 1fr;
    }
  }
</style>
