/**
 * Pure TypeScript helpers for the Adaptive Obsidian Dubbing Wizard & Job Inspector.
 *
 * Keeps all contract mapping, thin-delta payload building, validation, and dynamic
 * capability option synthesis testable without mounting Svelte components.
 */

import {
  buildTtsModelOptions,
  mergeDynamicOptions,
  type DubbingBatchPlanOptions,
  type DubbingBatchPlanPayload,
  type DubbingCapabilitiesResponse,
  type DubbingHandoverContext,
  type DubbingHealthResponse,
  type DubbingOptionsOverride,
  type DubbingRuntimeSettings,
  type DubbingVoice,
  type DynamicOptionMeta,
  type DynamicSelectOption,
  type IntroOutroPolicy,
  type OnItemErrorPolicy,
  type StyleGenreCategory,
  type StyleGenrePreset,
  type SubtitleWaterfallOptions,
  type UnknownFallbackStrategy,
  type WizardPreflightItemResult,
} from '$lib/api/dubbing';

export type PublishMode = 'auto' | 'sidecar_mka' | 'remux_mkv';
export type VoiceMode = 'multi_voice' | 'single_voice';

export interface EngineOverrideValues {
  model: string;
  separation_mode: string;
  mix_mode: string;
  asr_backend_policy: string;
  enable_seed_vc: boolean;
  enable_sensevoice_ser: boolean;
  enable_broadcast_mix: boolean;
  enable_flashsr_48k: boolean;
  enable_acoustic_transfer: boolean;
  enable_self_healing_qc: boolean;
  max_qc_retakes_per_job: number;
  style_genre: string;
  honorific_hint: string;
  export_stage_compare_mkv: boolean;
}

export const ENGINE_OVERRIDE_KEYS: ReadonlyArray<keyof EngineOverrideValues> = [
  'model',
  'separation_mode',
  'mix_mode',
  'asr_backend_policy',
  'enable_seed_vc',
  'enable_sensevoice_ser',
  'enable_broadcast_mix',
  'enable_flashsr_48k',
  'enable_acoustic_transfer',
  'enable_self_healing_qc',
  'max_qc_retakes_per_job',
  'style_genre',
  'honorific_hint',
  'export_stage_compare_mkv',
];

export const MODEL_META: Record<string, DynamicOptionMeta> = {
  eleven_v4: { label: 'eleven_v4', sub: 'Flagship expressive' },
  eleven_v4_turbo: { label: 'eleven_v4_turbo', sub: 'Faster & lower cost' },
  eleven_v3: { label: 'eleven_v3', sub: 'Expressive v3' },
  eleven_flash_v2_5: { label: 'eleven_flash_v2_5', sub: 'Ultra-fast' },
};

export const SEPARATION_META: Record<string, DynamicOptionMeta> = {
  '3stem_roformer_bandit': {
    label: '3-Stem RoFormer + BandIt (Recommended)',
    sub: 'Cleanest Speech / Music / SFX split',
  },
  '3stem_bandit': { label: '3-Stem BandIt', sub: 'Balanced 3-stem separation' },
  '2stem_demucs': { label: '2-Stem Demucs', sub: 'Lower VRAM usage' },
};

export const MIX_MODE_META: Record<string, DynamicOptionMeta> = {
  broadcast_v5: {
    label: 'Broadcast v5 (Recommended)',
    sub: '3-stem mid-band ducking, -20 LUFS, preserves 5.1',
  },
  demucs: { label: 'Stem Mix (Demucs)', sub: 'Keep music & SFX clean' },
  ducking: { label: 'Ducking', sub: 'Lower original audio' },
};

export const ACCENT_META: Record<string, DynamicOptionMeta> = {
  auto: { label: 'Auto', sub: 'Match series or Northern default' },
  northern: { label: 'Northern', sub: 'Ha Noi / Bac' },
  southern: { label: 'Southern', sub: 'Sai Gon / Nam' },
  central: { label: 'Central', sub: 'Mien Trung' },
  standard: { label: 'Standard', sub: 'Neutral broadcast' },
};

export const ASR_POLICY_META: Record<string, DynamicOptionMeta> = {
  whisper_only: {
    label: 'Whisper Only (large-v3 CUDA · Recommended)',
    sub: 'faster-whisper large-v3 CUDA + Silero VAD + DTW',
  },
  auto_sota: {
    label: 'Auto Best ASR',
    sub: 'Prefer verified subtitles, fallback automatically',
  },
};

export const FALLBACK_STYLE_GENRE_CATEGORIES: ReadonlyArray<StyleGenreCategory> = [
  {
    id: 'kids_family',
    label: 'Thiếu nhi & Gia đình',
    description: 'Phim mầm non nhân hóa (Việt hóa ấm áp) hoặc hoạt hình gia đình mọi lứa tuổi (giữ tên gốc).',
    tmdb_genre_ids: [10762, 10751, 16],
  },
  {
    id: 'animation',
    label: 'Hoạt hình / Anime / Donghua',
    description: 'Phân tách rõ Donghua Hán-Việt (ZH), Anime Nhật (JA), và Hoạt hình Âu-Mỹ Teen/Adult.',
    tmdb_genre_ids: [16, 10759, 10765],
  },
  {
    id: 'live_action',
    label: 'Phim truyện & Series',
    description: 'Kiếm hiệp/Tiên hiệp, Cung đình Hoa ngữ, Sageuk Hàn, Cổ điển Phương Tây, Hiện đại, Hình sự/Hành động.',
    tmdb_genre_ids: [18, 28, 12, 35, 80, 14, 36, 9648, 10749, 878, 53, 10752, 37],
  },
  {
    id: 'non_fiction',
    label: 'Tài liệu / Thuyết minh & Show thực tế',
    description: 'Văn phong phát thanh chuẩn thuật ngữ hoặc khẩu ngữ sinh động cho chương trình giải trí.',
    tmdb_genre_ids: [99, 10763, 10764, 10767],
  },
];

export const FALLBACK_STYLE_GENRE_PRESETS: ReadonlyArray<StyleGenrePreset> = [
  {
    id: 'preschool_kids',
    category_id: 'kids_family',
    category_label: 'Thiếu nhi & Gia đình',
    label: 'Mầm non (TV-Y / Nhân hóa)',
    naming_policy: 'localize_species_kinship',
    tmdb_genre_ids: [10762, 10751, 16],
    default_honorific_hint: 'bố/mẹ - con, cô/thầy/bác - các con/cháu, bạn nhỏ mình - cậu hoặc anh/chị - em',
    description: 'Việt hóa ấm áp danh xưng + loài cho phim mầm non (tránh hybrid nửa Anh nửa Việt).',
  },
  {
    id: 'family_all_ages',
    category_id: 'kids_family',
    category_label: 'Thiếu nhi & Gia đình',
    label: 'Gia đình / Hoạt hình mọi lứa tuổi',
    naming_policy: 'preserve_proper_names',
    tmdb_genre_ids: [10751, 16, 12],
    default_honorific_hint: 'bố/mẹ - con, ông/bà - cháu, mình - cậu, anh/chị - em',
    description: 'Giữ nguyên tên riêng quốc tế; văn phong trong sáng, ấm áp, lễ phép cho cả gia đình.',
  },
  {
    id: 'donghua_xianxia',
    category_id: 'animation',
    category_label: 'Hoạt hình / Anime / Donghua',
    label: 'Donghua Tu tiên / Kiếm hiệp (ZH)',
    naming_policy: 'sino_vietnamese_strict',
    tmdb_genre_ids: [16, 10759, 10765, 14, 28],
    default_honorific_hint: 'tại hạ - các hạ, huynh - đệ, sư huynh/sư tỷ - sư đệ/sư muội, sư phụ - đệ tử, tiền bối - vãn bối, bổn tọa / lão phu',
    description: 'Hán-Việt 100% tên nhân vật, tông môn, chiêu thức, cảnh giới tu tiên; cấm đại từ hiện đại.',
  },
  {
    id: 'anime_action_shonen',
    category_id: 'animation',
    category_label: 'Hoạt hình / Anime / Donghua',
    label: 'Anime Hành động / Fantasy (JA)',
    naming_policy: 'preserve_japanese_names',
    tmdb_genre_ids: [16, 10759, 10765, 28, 14],
    default_honorific_hint: 'cậu - tớ, anh/chị - em, tiền bối - hậu bối, ngươi - ta (khi đối đầu phản diện / fantasy)',
    description: 'Giữ tên Nhật tự nhiên, thoại giàu nhịp cảm xúc hành động, phân rõ đồng đội và đối thủ.',
  },
  {
    id: 'anime_slice_romance',
    category_id: 'animation',
    category_label: 'Hoạt hình / Anime / Donghua',
    label: 'Anime Học đường / Đời thường (JA)',
    naming_policy: 'preserve_japanese_names',
    tmdb_genre_ids: [16, 35, 18, 10749],
    default_honorific_hint: 'cậu - tớ, mình - cậu, anh/chị - em, tiền bối - hậu bối, thầy/cô - em',
    description: 'Giữ tên Nhật, thoại mềm mại đời thường học đường và tình cảm.',
  },
  {
    id: 'western_adult_anim',
    category_id: 'animation',
    category_label: 'Hoạt hình / Anime / Donghua',
    label: 'Hoạt hình Âu-Mỹ Teen / Adult',
    naming_policy: 'preserve_international_names',
    tmdb_genre_ids: [16, 28, 878, 53, 80, 10759, 10765],
    default_honorific_hint: 'tôi - anh/cô/cậu, anh/chị - em, mày - tao (khi xung đột căng thẳng)',
    description: 'Giữ tên quốc tế, khẩu ngữ hiện đại sắc gọn đúng tâm lý Teen/Adult (TV-14 / TV-MA).',
  },
  {
    id: 'zh_wuxia_xianxia',
    category_id: 'live_action',
    category_label: 'Phim truyện & Series',
    label: 'Kiếm hiệp / Tiên hiệp Hoa ngữ (Hán-Việt)',
    naming_policy: 'sino_vietnamese_strict',
    tmdb_genre_ids: [28, 12, 14, 18, 10759, 10765],
    default_honorific_hint: 'tại hạ - các hạ, huynh - đệ, sư huynh/sư tỷ - sư đệ/sư muội, đại ca - hiền đệ, sư phụ - đệ tử, tiền bối - vãn bối, bổn tọa / lão phu',
    description: 'Hán-Việt 100% tên riêng, môn phái, chiêu thức, địa danh; xưng hô giang hồ cổ điển; cấm đại từ hiện đại.',
  },
  {
    id: 'zh_period_palace',
    category_id: 'live_action',
    category_label: 'Phim truyện & Series',
    label: 'Cổ trang / Cung đình Hoa ngữ (Hán-Việt)',
    naming_policy: 'sino_vietnamese_strict',
    tmdb_genre_ids: [18, 36, 10768],
    default_honorific_hint: 'trẫm / bệ hạ - thần / vi thần / nô tỳ, điện hạ, công tử / tiểu thư, phu quân - nương tử, lão gia - phu nhân',
    description: 'Hán-Việt 100% tên và tước vị; xưng hô tôn ti triều đình và gia tộc cổ đại chuẩn mực.',
  },
  {
    id: 'kr_historical_sageuk',
    category_id: 'live_action',
    category_label: 'Phim truyện & Series',
    label: 'Cổ trang Hàn Quốc (Sageuk)',
    naming_policy: 'preserve_korean_romanized_names',
    tmdb_genre_ids: [18, 36, 10768],
    default_honorific_hint: 'bệ hạ / điện hạ - thần / hạ thần, đại nhân, công tử / tiểu thư, phu nhân',
    description: 'Xưng hô cung đình Joseon/triều đình chuẩn mực nhưng giữ tên riêng phiên âm Hàn Quốc.',
  },
  {
    id: 'western_period_fantasy',
    category_id: 'live_action',
    category_label: 'Phim truyện & Series',
    label: 'Cổ điển / Giả tưởng Phương Tây',
    naming_policy: 'preserve_western_names',
    tmdb_genre_ids: [14, 36, 18, 12, 10765],
    default_honorific_hint: 'bệ hạ, lãnh chúa, công tước, bá tước, phu nhân, hiệp sĩ, ngài - tôi, ta - ngươi',
    description: 'Giữ tên Âu-Mỹ; xưng hô quý tộc/trung cổ Phương Tây; cấm từ Hán-Việt giang hồ.',
  },
  {
    id: 'modern_drama_romance',
    category_id: 'live_action',
    category_label: 'Phim truyện & Series',
    label: 'Hiện đại / Tâm lý / Tình cảm',
    naming_policy: 'preserve_modern_names',
    tmdb_genre_ids: [18, 35, 10749, 10766],
    default_honorific_hint: 'anh/chị - em, tôi - anh/chị, bố/mẹ - con, cậu - tớ theo đúng vai vế gia đình và xã hội',
    description: 'Khẩu ngữ tiếng Việt tự nhiên đời thường theo vai vế gia đình, công sở và tình cảm.',
  },
  {
    id: 'crime_action_thriller',
    category_id: 'live_action',
    category_label: 'Phim truyện & Series',
    label: 'Hình sự / Hành động / Sci-Fi',
    naming_policy: 'preserve_modern_names',
    tmdb_genre_ids: [28, 80, 53, 878, 9648, 10752, 10759],
    default_honorific_hint: 'sếp / đội trưởng / chỉ huy - tôi, anh/cô - tôi, mày - tao (khi xung đột căng thẳng)',
    description: 'Câu thoại ngắn, đanh gọn, tốc độ cao; chuẩn cấp bậc điều tra/chiến thuật.',
  },
  {
    id: 'documentary_narration',
    category_id: 'non_fiction',
    category_label: 'Tài liệu / Thuyết minh & Show thực tế',
    label: 'Tài liệu / Khoa học / Tin tức',
    naming_policy: 'accurate_terminology',
    tmdb_genre_ids: [99, 10763],
    default_honorific_hint: 'chúng ta, quý vị, người dẫn — văn phong trung tính, chuẩn xác, chuẩn phát thanh',
    description: 'Trung tính, chuẩn xác, rõ thuật ngữ khoa học/tài liệu, nhịp phát thanh chuyên nghiệp.',
  },
  {
    id: 'reality_variety',
    category_id: 'non_fiction',
    category_label: 'Tài liệu / Thuyết minh & Show thực tế',
    label: 'Show thực tế / Giải trí / Talkshow',
    naming_policy: 'natural_conversational',
    tmdb_genre_ids: [10764, 10767],
    default_honorific_hint: 'anh/chị - em, mình - các bạn, quý vị khán giả — khẩu ngữ sinh động tự nhiên',
    description: 'Tự nhiên, sinh động, khẩu ngữ MC và khách mời giải trí.',
  },
];

export const FALLBACK_STYLE_GENRE_ALIASES: Record<string, string> = {
  wuxia_xianxia: 'zh_wuxia_xianxia',
  period_palace: 'zh_period_palace',
  anime_action: 'anime_action_shonen',
  family: 'preschool_kids',
  modern: 'modern_drama_romance',
  documentary: 'documentary_narration',
};

export interface StyleGenreCatalog {
  categories: StyleGenreCategory[];
  presets: StyleGenrePreset[];
  aliases: Record<string, string>;
}

/**
 * Returns the live 2-tier `STYLE_GENRE_PRESETS` catalog from Dubarr
 * `GET /api/dubbing/capabilities`, falling back to the v6.2.0 4×14+6 catalog.
 */
export function getStyleGenreCatalog(
  capabilities: DubbingCapabilitiesResponse | null | undefined,
): StyleGenreCatalog {
  const categories =
    Array.isArray(capabilities?.style_genre_categories) &&
    capabilities.style_genre_categories.length > 0
      ? capabilities.style_genre_categories
      : [...FALLBACK_STYLE_GENRE_CATEGORIES];
  const presets =
    Array.isArray(capabilities?.style_genre_presets) &&
    capabilities.style_genre_presets.length > 0
      ? capabilities.style_genre_presets
      : [...FALLBACK_STYLE_GENRE_PRESETS];
  const aliases: Record<string, string> =
    capabilities?.style_genre_aliases &&
    typeof capabilities.style_genre_aliases === 'object' &&
    Object.keys(capabilities.style_genre_aliases).length > 0
      ? capabilities.style_genre_aliases
      : { ...FALLBACK_STYLE_GENRE_ALIASES };
  return { categories, presets, aliases };
}

/** Resolves a preset ID or legacy alias (e.g. `wuxia_xianxia` -> `zh_wuxia_xianxia`). */
export function resolveStyleGenrePresetId(
  rawId: string | null | undefined,
  catalog: StyleGenreCatalog,
): string {
  const trimmed = typeof rawId === 'string' ? rawId.trim() : '';
  if (!trimmed || trimmed === 'auto') return 'auto';
  return catalog.aliases[trimmed] ?? trimmed;
}

/** Finds the matching `StyleGenrePreset` after resolving legacy aliases. */
export function findStyleGenrePreset(
  rawId: string | null | undefined,
  catalog: StyleGenreCatalog,
): StyleGenrePreset | null {
  const resolved = resolveStyleGenrePresetId(rawId, catalog);
  if (resolved === 'auto') return null;
  return catalog.presets.find((p) => p.id === resolved) ?? null;
}

/** Returns the parent `category_id` for a preset (or `'auto'` when unset/unmatched). */
export function deriveStyleGenreCategoryId(
  rawPresetId: string | null | undefined,
  catalog: StyleGenreCatalog,
): string {
  return findStyleGenrePreset(rawPresetId, catalog)?.category_id ?? 'auto';
}

/** Human-readable label for a preset's `naming_policy`. */
export function formatNamingPolicyLabel(policy: string | null | undefined): string {
  switch ((policy ?? '').trim().toLowerCase()) {
    case 'localize_species_kinship':
      return 'Localize species & kinship';
    case 'preserve_proper_names':
      return 'Preserve proper names';
    case 'sino_vietnamese_strict':
      return 'Sino-Vietnamese (100% Hán-Việt)';
    case 'preserve_japanese_names':
      return 'Preserve Japanese names';
    case 'preserve_korean_romanized_names':
      return 'Preserve Korean romanized names';
    case 'preserve_western_names':
      return 'Preserve Western names';
    case 'preserve_international_names':
      return 'Preserve international names';
    case 'preserve_modern_names':
      return 'Preserve modern names';
    case 'accurate_terminology':
      return 'Accurate broadcast terminology';
    case 'natural_conversational':
      return 'Natural conversational';
    default:
      return policy ? policy.replace(/_/g, ' ') : '';
  }
}

/** Builds `LucianSelect` options for the Main Category dropdown (tier 1). */
export function buildStyleGenreCategoryOptions(catalog: StyleGenreCatalog): DynamicSelectOption[] {
  return [
    {
      value: 'auto',
      label: 'Auto (TMDB Smart Detect)',
      sub: '0-token metadata detection',
    },
    ...catalog.categories.map((cat) => ({
      value: cat.id,
      label: cat.label,
      ...(cat.description ? { sub: cat.description } : {}),
    })),
  ];
}

/** Builds `LucianSelect` options for the Sub-Genre Preset dropdown (tier 2). */
export function buildStyleGenrePresetOptions(
  categoryId: string | null | undefined,
  catalog: StyleGenreCatalog,
): DynamicSelectOption[] {
  const cleanCat = typeof categoryId === 'string' ? categoryId.trim() : '';
  const filtered =
    !cleanCat || cleanCat === 'auto'
      ? catalog.presets
      : catalog.presets.filter((p) => p.category_id === cleanCat);
  return [
    {
      value: 'auto',
      label: 'Auto (TMDB Smart Detect)',
      sub: 'Let Dubarr choose from TMDB metadata',
    },
    ...filtered.map((preset) => {
      const policyText = formatNamingPolicyLabel(preset.naming_policy);
      const sub =
        !cleanCat || cleanCat === 'auto'
          ? preset.category_label || policyText || undefined
          : policyText || preset.description || undefined;
      return sub ? { value: preset.id, label: preset.label, sub } : { value: preset.id, label: preset.label };
    }),
  ];
}

export const STYLE_GENRE_OPTIONS: DynamicSelectOption[] = [
  { value: 'auto', label: 'Auto (TMDB Smart Detect)' },
  ...FALLBACK_STYLE_GENRE_PRESETS.map((p) => ({
    value: p.id,
    label: p.label,
    sub: p.category_label,
  })),
];

export const INTRO_POLICY_OPTIONS: DynamicSelectOption[] = [
  { value: 'dub_all', label: 'Dub All', sub: 'Process full runtime (safe default)' },
  { value: 'skip_intro_outro', label: 'Skip Intro & Outro', sub: 'Keep original OP/ED songs' },
  { value: 'skip_outro_only', label: 'Skip Outro Only', sub: 'Keep end credits original' },
];

export const UNKNOWN_FALLBACK_OPTIONS: DynamicSelectOption[] = [
  {
    value: 'recommended_voice',
    label: 'Recommended Fallback Voice',
    sub: 'Use matched voice for unknown speakers',
  },
  {
    value: 'keep_original',
    label: 'Keep Original Audio',
    sub: 'Leave unmatched lines untouched',
  },
];

export const ON_ITEM_ERROR_OPTIONS: DynamicSelectOption[] = [
  {
    value: 'skip_and_retry_end',
    label: 'Skip & Retry at End',
    sub: 'Continue season, retry failed items once',
  },
  {
    value: 'stop_batch',
    label: 'Stop Batch Immediately',
    sub: 'Halt remaining items on first error',
  },
];

export const PUBLISH_MODE_OPTIONS: ReadonlyArray<{
  value: PublishMode;
  label: string;
  description: string;
}> = [
  {
    value: 'auto',
    label: 'Auto',
    description: 'Uses sidecar .mka for hardlinked files to protect seeding, remuxes standalone files.',
  },
  {
    value: 'sidecar_mka',
    label: 'Sidecar .mka',
    description: 'Creates a separate Vietnamese audio track without modifying the source video.',
  },
  {
    value: 'remux_mkv',
    label: 'Remux .mkv',
    description: 'Embeds the Vietnamese audio track directly inside the MKV container.',
  },
];

/**
 * Formats a zero-padded season scope reference matching `parse_series_season()`
 * in `backend/crates/core/src/app/dubbing/expand.rs` (`tv:<series_id>:s<NN>`).
 */
export function buildSeasonScopeRef(seriesId: number, seasonNumber: number): string {
  const safeSeries = Math.max(1, Math.trunc(seriesId));
  const safeSeason = Math.max(0, Math.trunc(seasonNumber));
  return `tv:${safeSeries}:s${String(safeSeason).padStart(2, '0')}`;
}

/**
 * Derives the canonical Dubarr v6.1.3 Series Localization Bible scope key:
 * - TV (`episode` / `season` / `series`) with `tmdb_id` -> `tmdb:tv:{tmdb_id}`
 * - Movie with `tmdb_id` -> `tmdb:movie:{tmdb_id}`
 * - Fallback -> `preflightScopeKey || context.scope_ref`
 */
export function deriveSeriesBibleScopeKey(
  context: DubbingHandoverContext | null | undefined,
  preflightScopeKey?: string | null,
): string {
  if (!context) return (preflightScopeKey ?? '').trim();
  const firstItem = context.items?.[0];
  const tmdbId = firstItem?.tmdb_id;
  if (typeof tmdbId === 'number' && Number.isFinite(tmdbId) && tmdbId > 0) {
    if (context.scope === 'movie' || firstItem?.media_type === 'movie') {
      return `tmdb:movie:${Math.trunc(tmdbId)}`;
    }
    return `tmdb:tv:${Math.trunc(tmdbId)}`;
  }
  return (preflightScopeKey ?? context.scope_ref ?? '').trim();
}

/**
 * Parses a human-friendly range string (e.g. `"1-5"`, `"E02-E08"`, `"1, 3, 5"`)
 * into 0-based indices within `[0, totalCount - 1]`.
 */
export function parseEpisodeRange(input: string, totalCount: number): number[] {
  if (totalCount <= 0) return [];
  const cleaned = input.trim().toUpperCase();
  if (!cleaned) return [];
  const picked = new Set<number>();

  for (const rawPart of cleaned.split(',')) {
    const part = rawPart.trim().replace(/\bE/g, '');
    if (!part) continue;
    const rangeMatch = part.match(/^(\d+)\s*[-–:]\s*(\d+)$/);
    if (rangeMatch) {
      const start = Number.parseInt(rangeMatch[1], 10);
      const end = Number.parseInt(rangeMatch[2], 10);
      if (Number.isFinite(start) && Number.isFinite(end)) {
        const lo = Math.max(1, Math.min(start, end));
        const hi = Math.min(totalCount, Math.max(start, end));
        for (let i = lo; i <= hi; i += 1) picked.add(i - 1);
      }
      continue;
    }
    const single = Number.parseInt(part, 10);
    if (Number.isFinite(single) && single >= 1 && single <= totalCount) {
      picked.add(single - 1);
    }
  }
  return [...picked].sort((a, b) => a - b);
}

export interface WizardDerivedDefaults {
  voiceMode: VoiceMode;
  accent: string;
  introPolicy: IntroOutroPolicy;
  enableSegmentDbLookup: boolean;
  enableEmotionDirector: boolean;
  unknownFallbackStrategy: UnknownFallbackStrategy;
  activeTtsProvider: string;
  engine: EngineOverrideValues;
}

/**
 * Initializes live wizard defaults strictly from Dubarr's `runtime-settings`,
 * `capabilities`, and `health`, falling back to Dubarr v6.1.3 Studio Clean defaults.
 */
export function deriveWizardDefaults(
  runtime: DubbingRuntimeSettings | null,
  capabilities: DubbingCapabilitiesResponse | null,
  health: DubbingHealthResponse | null,
): WizardDerivedDefaults {
  const rawVoiceMode = String(runtime?.default_voice_mode ?? 'multi_voice').trim().toLowerCase();
  const voiceMode: VoiceMode = rawVoiceMode === 'single_voice' ? 'single_voice' : 'multi_voice';

  const rawIntro = String(
    runtime?.default_intro_outro_policy ?? health?.default_intro_outro_policy ?? 'dub_all',
  )
    .trim()
    .toLowerCase();
  const introPolicy: IntroOutroPolicy =
    rawIntro === 'skip_intro_outro' || rawIntro === 'skip_outro_only' ? rawIntro : 'dub_all';

  const rawFallback = String(
    runtime?.unknown_fallback_strategy ?? health?.unknown_fallback_strategy ?? 'recommended_voice',
  )
    .trim()
    .toLowerCase();
  const unknownFallbackStrategy: UnknownFallbackStrategy =
    rawFallback === 'keep_original' ? 'keep_original' : 'recommended_voice';

  const modelOptions = buildTtsModelOptions(
    capabilities,
    health,
    runtime?.elevenlabs_default_model,
    MODEL_META,
  );
  const model =
    (typeof runtime?.elevenlabs_default_model === 'string' &&
      runtime.elevenlabs_default_model.trim()) ||
    modelOptions[0]?.value ||
    'eleven_v4';

  const separationMode =
    (typeof runtime?.separation_mode === 'string' && runtime.separation_mode.trim()) ||
    '3stem_roformer_bandit';
  const mixMode =
    (typeof runtime?.default_mix_mode === 'string' && runtime.default_mix_mode.trim()) ||
    'broadcast_v5';
  const accent =
    (typeof runtime?.preferred_vi_accent === 'string' && runtime.preferred_vi_accent.trim()) ||
    'auto';
  const activeTtsProvider =
    (typeof capabilities?.active_tts_provider === 'string' &&
      capabilities.active_tts_provider.trim()) ||
    (typeof runtime?.tts_provider === 'string' && runtime.tts_provider.trim()) ||
    '';

  const maxRetakesRaw = runtime?.max_qc_retakes_per_job;
  const maxRetakes =
    typeof maxRetakesRaw === 'number' && Number.isFinite(maxRetakesRaw)
      ? Math.max(0, Math.min(5, Math.trunc(maxRetakesRaw)))
      : 2;

  return {
    voiceMode,
    accent,
    introPolicy,
    enableSegmentDbLookup:
      runtime?.enable_segment_db_lookup ?? health?.enable_segment_db_lookup ?? true,
    enableEmotionDirector: runtime?.default_enable_emotion_director !== false,
    unknownFallbackStrategy,
    activeTtsProvider,
    engine: {
      model,
      separation_mode: separationMode,
      mix_mode: mixMode,
      asr_backend_policy:
        typeof runtime?.asr_backend_policy === 'string' && runtime.asr_backend_policy.trim()
          ? runtime.asr_backend_policy.trim()
          : 'whisper_only',
      enable_seed_vc: Boolean(runtime?.enable_seed_vc),
      enable_sensevoice_ser: Boolean(runtime?.enable_sensevoice_ser),
      enable_broadcast_mix: Boolean(runtime?.enable_broadcast_mix),
      enable_flashsr_48k: Boolean(runtime?.enable_flashsr_48k),
      enable_acoustic_transfer: Boolean(runtime?.enable_acoustic_transfer),
      enable_self_healing_qc:
        typeof runtime?.enable_self_healing_qc === 'boolean'
          ? runtime.enable_self_healing_qc
          : true,
      max_qc_retakes_per_job: maxRetakes,
      style_genre:
        typeof runtime?.style_genre === 'string' && runtime.style_genre.trim()
          ? resolveStyleGenrePresetId(runtime.style_genre, getStyleGenreCatalog(capabilities))
          : 'auto',
      honorific_hint:
        typeof runtime?.honorific_hint === 'string' ? runtime.honorific_hint : '',
      export_stage_compare_mkv: Boolean(runtime?.export_stage_compare_mkv),
    },
  };
}

/**
 * Computes a thin delta containing only engine override fields that differ
 * from live Dubarr defaults. Returns `{}` when nothing was customized.
 */
export function buildEngineOverrideDelta(
  draft: EngineOverrideValues,
  defaults: EngineOverrideValues,
): Partial<DubbingOptionsOverride> {
  const delta: Record<string, unknown> = {};
  for (const key of ENGINE_OVERRIDE_KEYS) {
    const nextVal = draft[key];
    const baseVal = defaults[key];
    if (typeof nextVal === 'string') {
      const n = nextVal.trim();
      const b = typeof baseVal === 'string' ? baseVal.trim() : '';
      if (n !== b && (n !== '' || b !== '')) {
        delta[key] = n;
      }
    } else if (nextVal !== baseVal) {
      delta[key] = nextVal;
    }
  }
  return delta as Partial<DubbingOptionsOverride>;
}

export function countModifiedOverrides(delta: Partial<DubbingOptionsOverride>): number {
  return Object.keys(delta).length;
}

/**
 * Ensures at least one subtitle fallback tier remains enabled.
 * Returns the unchanged object if toggling `key` to `false` would disable all 3.
 */
export function toggleSubtitleWaterfall(
  current: {
    prefer_sidecar_embedded: boolean;
    enable_flasharr_search: boolean;
    enable_asr_fallback: boolean;
  },
  key: 'prefer_sidecar_embedded' | 'enable_flasharr_search' | 'enable_asr_fallback',
  nextValue: boolean,
): {
  changed: boolean;
  waterfall: {
    prefer_sidecar_embedded: boolean;
    enable_flasharr_search: boolean;
    enable_asr_fallback: boolean;
  };
} {
  const candidate = { ...current, [key]: nextValue };
  const activeCount =
    Number(candidate.prefer_sidecar_embedded) +
    Number(candidate.enable_flasharr_search) +
    Number(candidate.enable_asr_fallback);
  if (activeCount === 0) {
    return { changed: false, waterfall: current };
  }
  return { changed: true, waterfall: candidate };
}

export interface BuildDynamicEngineOptionsResult {
  modelOptions: DynamicSelectOption[];
  separationOptions: DynamicSelectOption[];
  mixModeOptions: DynamicSelectOption[];
  accentOptions: DynamicSelectOption[];
  asrPolicyOptions: DynamicSelectOption[];
}

export function buildDynamicEngineOptions(
  capabilities: DubbingCapabilitiesResponse | null,
  health: DubbingHealthResponse | null,
  defaults: WizardDerivedDefaults,
): BuildDynamicEngineOptionsResult {
  return {
    modelOptions: buildTtsModelOptions(capabilities, health, defaults.engine.model, MODEL_META),
    separationOptions: mergeDynamicOptions(
      capabilities?.separation_modes,
      defaults.engine.separation_mode,
      SEPARATION_META,
    ),
    mixModeOptions: mergeDynamicOptions(
      capabilities?.mix_modes,
      defaults.engine.mix_mode,
      MIX_MODE_META,
    ),
    accentOptions: mergeDynamicOptions(
      capabilities?.preferred_vi_accents,
      defaults.accent,
      ACCENT_META,
    ),
    asrPolicyOptions: mergeDynamicOptions(
      capabilities?.asr_backend_policies,
      defaults.engine.asr_backend_policy,
      ASR_POLICY_META,
    ),
  };
}

export interface VoiceFilterInput {
  voices: DubbingVoice[];
  search: string;
  gender: string;
  accent: string;
}

/**
 * Independent client-side voice filter for Single Narrator mode.
 * Never truncates the matching result list.
 */
export function filterVoices(input: VoiceFilterInput): DubbingVoice[] {
  const needle = input.search.trim().toLowerCase();
  const gender = input.gender.trim().toLowerCase();
  const accent = input.accent.trim().toLowerCase();

  return input.voices.filter((voice) => {
    const labels = (voice.labels && typeof voice.labels === 'object' ? voice.labels : {}) as Record<
      string,
      unknown
    >;
    if (gender && gender !== 'all') {
      const vg = String(labels.gender ?? '').trim().toLowerCase();
      if (!vg || !vg.includes(gender)) return false;
    }
    if (accent && accent !== 'all') {
      const va = String(labels.accent ?? labels.region ?? '').trim().toLowerCase();
      if (!va || !va.includes(accent)) return false;
    }
    if (!needle) return true;
    const hay = [
      voice.name,
      voice.voice_id,
      String(labels.description ?? ''),
      String(labels.gender ?? ''),
      String(labels.accent ?? ''),
      String(labels.use_case ?? ''),
    ]
      .join(' ')
      .toLowerCase();
    return hay.includes(needle);
  });
}

export interface NormalizedGateInfo {
  title: string;
  cause: string;
  preservedWork: string[];
  recommendedActions: string[];
  retryAfterSec: number | null;
}

/**
 * Normalizes Dubarr `gate_info` whether received flat or wrapped in `{ type, data }`.
 */
export function normalizeGateInfo(
  raw: unknown,
  status: string,
): NormalizedGateInfo | null {
  if (!raw || typeof raw !== 'object') return null;
  const obj = raw as Record<string, unknown>;
  const data =
    obj.data && typeof obj.data === 'object' && !Array.isArray(obj.data)
      ? (obj.data as Record<string, unknown>)
      : obj;
  const gate =
    data.gate_info && typeof data.gate_info === 'object' && !Array.isArray(data.gate_info)
      ? (data.gate_info as Record<string, unknown>)
      : data;

  const title =
    (typeof gate.title === 'string' && gate.title.trim()) ||
    `Action required: ${status.replace(/_/g, ' ')}`;
  const cause =
    (typeof gate.cause === 'string' && gate.cause.trim()) ||
    (typeof gate.reason === 'string' && gate.reason.trim()) ||
    '';
  const preservedWork = Array.isArray(gate.preserved_work)
    ? gate.preserved_work.filter((x): x is string => typeof x === 'string' && x.trim().length > 0)
    : [];
  const recommendedActions = Array.isArray(gate.recommended_actions)
    ? gate.recommended_actions.filter(
        (x): x is string => typeof x === 'string' && x.trim().length > 0,
      )
    : [];
  const retryAfterSec =
    typeof gate.retry_after_sec === 'number' && Number.isFinite(gate.retry_after_sec)
      ? gate.retry_after_sec
      : null;

  return { title, cause, preservedWork, recommendedActions, retryAfterSec };
}

export interface LaunchPayloadInput {
  context: DubbingHandoverContext;
  selectedPaths: Set<string>;
  clientRequestId: string;
  isSingleItem: boolean;
  sourceAudioTrackId: number | null;
  subtitleWaterfall: SubtitleWaterfallOptions;
  introPolicy: IntroOutroPolicy;
  enableSegmentDbLookup: boolean;
  voiceMode: VoiceMode;
  accent: string;
  defaultVoiceId: string | null;
  origVocalDuckDb: number;
  preCastAssignments: Record<
    string,
    string | { voice_id: string; provider?: string; lock?: boolean }
  >;
  unknownFallbackStrategy: UnknownFallbackStrategy;
  publishMode: PublishMode;
  exportViSrt: boolean;
  setViDefaultTrack: boolean;
  autoRefreshJellyfin: boolean;
  reviewInStudio?: boolean;
  pauseAfterTranslate?: boolean;
  approvedTranslationSrt?: string;
  forceOverwrite: boolean;
  onItemError: OnItemErrorPolicy;
  launchMode: 'auto' | 'pause_review';
  engineDelta: Partial<DubbingOptionsOverride>;
  defaults: WizardDerivedDefaults;
  styleGenre?: string | null;
  honorificHint?: string | null;
  preflightByPath?: Record<string, WizardPreflightItemResult>;
}

const FORBIDDEN_V62_OPTION_KEYS = new Set([
  'nine_router_model',
  'vlm_director_model',
  'upgrade_legacy_flash_model',
  'clef_verifier_model',
  'clef_verifier_enabled',
  'enable_asr_explicit',
  'whisper_model_explicit',
]);

/**
 * Builds a clean, contract-accurate `DubbingBatchPlanPayload` for Dubarr v6.2.0.
 * Never emits removed/nonexistent fields (`save_auto_dub_rule`,
 * `season_lang_rule`, `nine_router_model`, `vlm_director_model`,
 * `upgrade_legacy_flash_model`, `clef_verifier_model`, `clef_verifier_enabled`,
 * `enable_asr_explicit`, `whisper_model_explicit`).
 */
export function buildLaunchPayload(input: LaunchPayloadInput): DubbingBatchPlanPayload {
  const chosenItems = input.context.items.filter((item) =>
    input.isSingleItem ? true : input.selectedPaths.has(item.canonical_path),
  );

  const autoApprove = input.launchMode === 'auto';

  const options: DubbingBatchPlanOptions = {
    model: input.engineDelta.model ?? (input.defaults.engine.model || 'eleven_v4'),
    mix_mode: (input.engineDelta.mix_mode ??
      (input.defaults.engine.mix_mode || 'broadcast_v5')) as DubbingBatchPlanOptions['mix_mode'],
    separation_mode:
      input.engineDelta.separation_mode ??
      (input.defaults.engine.separation_mode || '3stem_roformer_bandit'),
    asr_backend_policy:
      input.engineDelta.asr_backend_policy ??
      (input.defaults.engine.asr_backend_policy || 'whisper_only'),
    enable_asr: Boolean(input.subtitleWaterfall.enable_asr_fallback),
    enable_emotion_director: input.defaults.enableEmotionDirector,
    enable_seed_vc: input.engineDelta.enable_seed_vc ?? input.defaults.engine.enable_seed_vc,
    enable_flashsr_48k:
      input.engineDelta.enable_flashsr_48k ?? input.defaults.engine.enable_flashsr_48k,
    enable_acoustic_transfer:
      input.engineDelta.enable_acoustic_transfer ??
      input.defaults.engine.enable_acoustic_transfer,
    voice_mode: input.voiceMode,
    publish_mode: input.publishMode,
    intro_outro_policy: input.introPolicy,
    enable_segment_db_lookup: input.enableSegmentDbLookup,
    subtitle_waterfall: {
      prefer_sidecar_embedded: Boolean(input.subtitleWaterfall.prefer_sidecar_embedded),
      enable_flasharr_search: Boolean(input.subtitleWaterfall.enable_flasharr_search),
      enable_asr_fallback: Boolean(input.subtitleWaterfall.enable_asr_fallback),
      ...(input.subtitleWaterfall.manual_subtitle_path
        ? { manual_subtitle_path: input.subtitleWaterfall.manual_subtitle_path }
        : {}),
    },
    export_vi_srt: input.exportViSrt,
    set_vi_default_track: input.setViDefaultTrack,
    auto_refresh_jellyfin: input.autoRefreshJellyfin,
    review_in_studio: Boolean(input.reviewInStudio),
    pause_after_translate: Boolean(input.pauseAfterTranslate),
    force: input.forceOverwrite,
    auto_approve: autoApprove,
    review_mode: autoApprove ? 'auto' : 'preview_required',
    output_policy: {
      mode: 'new_file',
      keep_background: true,
      embed_subtitles: input.exportViSrt,
      auto_publish: autoApprove,
      export_vi_srt: input.exportViSrt,
      set_vi_default_track: input.setViDefaultTrack,
      auto_refresh_jellyfin: input.autoRefreshJellyfin,
    },
  };

  if (input.accent.trim() && input.accent.trim() !== input.defaults.accent) {
    options.preferred_vi_accent = input.accent.trim();
  }
  if (!input.isSingleItem) {
    options.on_item_error = input.onItemError;
  }
  if (input.voiceMode === 'single_voice') {
    if (input.defaultVoiceId) options.default_voice_id = input.defaultVoiceId;
    options.orig_vocal_duck_db = input.origVocalDuckDb;
  } else {
    if (Object.keys(input.preCastAssignments).length > 0) {
      options.pre_cast_assignments = input.preCastAssignments;
    }
    if (input.unknownFallbackStrategy !== input.defaults.unknownFallbackStrategy) {
      options.unknown_fallback_strategy = input.unknownFallbackStrategy;
    }
  }

  const resolvedStyleGenre =
    (typeof input.styleGenre === 'string' && input.styleGenre.trim()) ||
    (typeof input.engineDelta.style_genre === 'string' && input.engineDelta.style_genre.trim()) ||
    (typeof input.defaults.engine.style_genre === 'string' &&
      input.defaults.engine.style_genre.trim()) ||
    'auto';
  options.style_genre = resolvedStyleGenre;

  const resolvedHonorificHint = (
    (typeof input.honorificHint === 'string' ? input.honorificHint : undefined) ??
    (typeof input.engineDelta.honorific_hint === 'string'
      ? input.engineDelta.honorific_hint
      : undefined) ??
    (typeof input.defaults.engine.honorific_hint === 'string'
      ? input.defaults.engine.honorific_hint
      : '')
  ).trim();
  if (resolvedHonorificHint) {
    options.honorific_hint = resolvedHonorificHint;
  }

  const trimmedApprovedSrt =
    typeof input.approvedTranslationSrt === 'string'
      ? input.approvedTranslationSrt.trim()
      : '';
  if (trimmedApprovedSrt) {
    options.approved_translation_srt = input.approvedTranslationSrt;
  }

  // Merge ONLY user-changed engine overrides (thin delta), never forwarding removed keys.
  for (const [key, value] of Object.entries(input.engineDelta)) {
    if (value !== undefined && !FORBIDDEN_V62_OPTION_KEYS.has(key)) {
      (options as Record<string, unknown>)[key] = value;
    }
  }

  return {
    scope: input.context.scope,
    scope_ref: input.context.scope_ref,
    title: input.context.title,
    client_request_id: input.clientRequestId,
    items: chosenItems.map((item) => ({
      file_id: String(item.library_file_id),
      path: item.canonical_path,
      label: item.label,
      media_type: item.media_type === 'movie' ? 'movie' : 'episode',
      library_movie_id: item.library_movie_id ?? undefined,
      library_series_id: item.library_series_id ?? undefined,
      library_file_id: item.library_file_id,
      tmdb_id: item.tmdb_id ?? undefined,
      tvdb_id: item.tvdb_id ?? undefined,
      imdb_id: item.imdb_id ?? undefined,
      season_number: item.season_number ?? undefined,
      episode_number: item.episode_number ?? undefined,
      ...(input.isSingleItem && input.sourceAudioTrackId != null
        ? { source_audio_track_id: input.sourceAudioTrackId }
        : {}),
      intro_outro_policy: input.introPolicy,
    })),
    options,
  };
}
