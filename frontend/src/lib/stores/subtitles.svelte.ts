/**
 * Embedded Bazarr-lite Subtitle & Media Stream Store (KR5.2, ADR 0020).
 *
 * Wraps the authenticated subtitle endpoints strictly through `$lib/api/client`:
 *   GET  /api/subtitles/file/:file_id  — probed pure-Rust MKV/MP4 tracks + stored subtitles
 *   POST /api/subtitles/search         — ranked VI/EN candidates across active providers
 *   POST /api/subtitles/download       — UTF-8 normalized sidecar download & persistence
 *   POST /api/subtitles/auto/:file_id  — embedded-first check + 1-click VI+EN auto-fetch
 *
 * Zero raw browser HTTP calls, zero `setInterval` polling.
 */

import { get, post } from '$lib/api/client';
import type { AudioTrackDto } from '$lib/api/generated/AudioTrackDto';
import type { ContainerFormatDto } from '$lib/api/generated/ContainerFormatDto';
import type { FileMediaTracksResponse } from '$lib/api/generated/FileMediaTracksResponse';
import type { SubtitleAutoRequest } from '$lib/api/generated/SubtitleAutoRequest';
import type { SubtitleCandidateDto } from '$lib/api/generated/SubtitleCandidateDto';
import type { SubtitleDownloadRequest } from '$lib/api/generated/SubtitleDownloadRequest';
import type { SubtitleEnsureOutcomeDto } from '$lib/api/generated/SubtitleEnsureOutcomeDto';
import type { SubtitleRecordDto } from '$lib/api/generated/SubtitleRecordDto';
import type { SubtitleSearchRequest } from '$lib/api/generated/SubtitleSearchRequest';
import type { VideoTrackDto } from '$lib/api/generated/VideoTrackDto';

export type {
  FileMediaTracksResponse,
  SubtitleAutoRequest,
  SubtitleCandidateDto,
  SubtitleDownloadRequest,
  SubtitleEnsureOutcomeDto,
  SubtitleRecordDto,
  SubtitleSearchRequest,
};

export const DEFAULT_SUBTITLE_LANGUAGES = ['vi', 'en'] as const;

const MAX_CONCURRENT_TRACK_LOADS = 6;

const ISO_LANG_ALIASES: Record<string, string> = {
  vi: 'vi',
  vie: 'vi',
  viet: 'vi',
  vietnamese: 'vi',
  en: 'en',
  eng: 'en',
  english: 'en',
  ja: 'ja',
  jpn: 'ja',
  japanese: 'ja',
  ko: 'ko',
  kor: 'ko',
  korean: 'ko',
  zh: 'zh',
  zho: 'zh',
  chi: 'zh',
  chinese: 'zh',
  fr: 'fr',
  fra: 'fr',
  fre: 'fr',
  french: 'fr',
  es: 'es',
  spa: 'es',
  spanish: 'es',
  de: 'de',
  deu: 'de',
  ger: 'de',
  german: 'de',
  pt: 'pt',
  por: 'pt',
  it: 'it',
  ita: 'it',
  ru: 'ru',
  rus: 'ru',
  th: 'th',
  tha: 'th',
  id: 'id',
  ind: 'id',
};

const PROVIDER_LABELS: Record<string, string> = {
  opensubtitles: 'OpenSubtitles',
  subdl: 'Subdl',
  podnapisi: 'Podnapisi',
  bazarr: 'Bazarr',
  embedded: 'Embedded',
  disk: 'Disk Sidecar',
  local: 'Disk Sidecar',
  dubarr: 'Dubarr AI (Whisper + OCR)',
};

export interface AudioBadgeSummary {
  label: string;
  codec: string;
  channelsLabel: string | null;
  language: string | null;
}

export interface LanguageSubtitleSummary {
  language: string;
  codeUpper: string;
  hasEmbedded: boolean;
  embeddedCodec: string | null;
  hasSidecar: boolean;
  sidecarFormat: string | null;
  sidecarPath: string | null;
  sidecarProvider: string | null;
  hearingImpaired: boolean;
  forced: boolean;
  kind: 'sidecar' | 'embedded' | 'both' | 'missing';
  badgeText: string;
}

export interface MediaTracksSummary {
  containerLabel: string | null;
  resolution: string | null;
  videoCodec: string | null;
  hdrBadge: string | null;
  audioBadges: AudioBadgeSummary[];
  vi: LanguageSubtitleSummary;
  en: LanguageSubtitleSummary;
  extraSubtitleLangs: string[];
}

/** Normalizes ISO-639-1 / ISO-639-2 / BCP-47 subtitle & audio language codes (e.g. `vie` -> `vi`, `en-US` -> `en`). */
export function normalizeSubtitleLang(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const cleaned = raw.trim().toLowerCase();
  if (!cleaned || cleaned === 'und' || cleaned === 'unk' || cleaned === 'unknown') {
    return null;
  }
  const direct = ISO_LANG_ALIASES[cleaned];
  if (direct) return direct;

  const primaryTag = cleaned.split(/[-_]/)[0] ?? '';
  if (ISO_LANG_ALIASES[primaryTag]) {
    return ISO_LANG_ALIASES[primaryTag];
  }
  if (/^[a-z]{2,3}$/.test(primaryTag)) {
    return primaryTag;
  }
  return null;
}

/** Formats a subtitle provider identifier for technical UI badges (`opensubtitles` -> `OpenSubtitles`). */
export function formatProviderName(provider: string | null | undefined): string {
  if (!provider) return 'Unknown';
  const key = provider.trim().toLowerCase();
  if (!key) return 'Unknown';
  if (PROVIDER_LABELS[key]) return PROVIDER_LABELS[key];
  return provider
    .trim()
    .split(/[-_\s]+/)
    .map((part) => (part ? part[0].toUpperCase() + part.slice(1) : ''))
    .join(' ');
}

/** Stable composite key identifying a candidate row during download tracking. */
export function subtitleCandidateKey(
  candidate: Pick<SubtitleCandidateDto, 'provider' | 'download_id' | 'language'>,
): string {
  const lang = normalizeSubtitleLang(candidate.language) ?? candidate.language.trim().toLowerCase();
  return `${candidate.provider.trim().toLowerCase()}:${candidate.download_id.trim()}:${lang}`;
}

function formatContainer(
  container: ContainerFormatDto | undefined,
  relativePath: string | undefined,
): string | null {
  switch (container) {
    case 'matroska':
      return 'MKV';
    case 'mp4':
      return 'MP4';
    case 'webm':
      return 'WEBM';
    case 'mpeg_ts':
      return 'TS';
    case 'avi':
      return 'AVI';
    default: {
      const ext = relativePath?.split('.').pop()?.trim().toLowerCase();
      if (ext === 'mkv') return 'MKV';
      if (ext === 'mp4' || ext === 'm4v' || ext === 'mov') return 'MP4';
      if (ext === 'webm') return 'WEBM';
      if (ext === 'ts' || ext === 'm2ts') return 'TS';
      if (ext === 'avi') return 'AVI';
      return null;
    }
  }
}

function classifyResolution(
  videoTracks: VideoTrackDto[],
  qualityHint: string | null | undefined,
): string | null {
  const primary = videoTracks.find((track) => track.width > 0 || track.height > 0);
  if (primary) {
    if (primary.width >= 3800 || primary.height >= 2000) return '2160p';
    if (primary.width >= 1900 || primary.height >= 1000) return '1080p';
    if (primary.width >= 1200 || primary.height >= 700) return '720p';
    return 'SD';
  }
  if (qualityHint) {
    const match = qualityHint.match(/\b(2160p|1080p|720p|576p|480p)\b/i);
    if (match) return match[1].toLowerCase();
    if (/\b(4k|uhd)\b/i.test(qualityHint)) return '2160p';
  }
  return null;
}

function normalizeVideoCodec(codec: string | undefined): string | null {
  if (!codec) return null;
  const raw = codec.trim();
  if (!raw) return null;
  const lower = raw.toLowerCase();
  if (
    lower === 'hevc' ||
    lower === 'h265' ||
    lower === 'h.265' ||
    lower === 'x265' ||
    lower === 'hev1' ||
    lower === 'hvc1'
  ) {
    return 'HEVC';
  }
  if (lower === 'av1' || lower === 'av01') return 'AV1';
  if (
    lower === 'h264' ||
    lower === 'h.264' ||
    lower === 'avc' ||
    lower === 'avc1' ||
    lower === 'x264'
  ) {
    return 'H.264';
  }
  if (lower === 'vp9' || lower === 'vp09') return 'VP9';
  if (lower === 'dolbyvision' || lower === 'dvh1' || lower === 'dvhe') return 'HEVC';
  return raw.toUpperCase();
}

function deriveHdrBadge(videoTracks: VideoTrackDto[]): string | null {
  for (const track of videoTracks) {
    const source = `${track.hdr_hint ?? ''} ${track.codec ?? ''}`.trim();
    if (!source) continue;
    if (/dolby\s*vision|dovi|\bdv\b|dvh1|dvhe/i.test(source)) return 'DV';
    if (/hdr10\+/i.test(source)) return 'HDR10+';
    if (/hdr10/i.test(source)) return 'HDR10';
    if (/\bhlg\b/i.test(source)) return 'HLG';
    if (/\bhdr\b/i.test(source)) return 'HDR';
  }
  return null;
}

function normalizeAudioCodec(codec: string): string {
  const raw = codec.trim();
  const lower = raw.toLowerCase();
  if (lower === 'eac3' || lower === 'e-ac-3' || lower === 'ec-3' || lower === 'dd+') return 'EAC3';
  if (lower === 'truehd' || lower === 'mlp') return 'TrueHD';
  if (lower === 'dts-hd' || lower === 'dtshd' || lower === 'dts-hd ma') return 'DTS-HD';
  if (lower === 'dts') return 'DTS';
  if (lower === 'ac3' || lower === 'ac-3' || lower === 'dd') return 'AC3';
  if (lower === 'aac' || lower.startsWith('mp4a')) return 'AAC';
  if (lower === 'flac') return 'FLAC';
  if (lower === 'opus') return 'Opus';
  if (lower === 'vorbis') return 'Vorbis';
  if (lower === 'pcm' || lower.startsWith('pcm_')) return 'PCM';
  return raw.toUpperCase();
}

function formatAudioChannels(channels: number | null | undefined): string | null {
  if (channels == null || channels <= 0) return null;
  if (channels === 8) return '7.1';
  if (channels === 7) return '6.1';
  if (channels === 6) return '5.1';
  if (channels === 2) return '2.0';
  if (channels === 1) return '1.0';
  return `${channels}ch`;
}

function summarizeAudioTracks(audioTracks: AudioTrackDto[]): AudioBadgeSummary[] {
  const seen: Record<string, true> = {};
  const badges: AudioBadgeSummary[] = [];
  for (const track of audioTracks) {
    if (!track.codec?.trim()) continue;
    const codec = normalizeAudioCodec(track.codec);
    const channelsLabel = formatAudioChannels(track.channels);
    const langNorm = normalizeSubtitleLang(track.language);
    const language = langNorm ? langNorm.toUpperCase() : null;
    const parts = [codec];
    if (channelsLabel) parts.push(channelsLabel);
    if (language) parts.push(language);
    const label = parts.join(' ');
    if (seen[label]) continue;
    seen[label] = true;
    badges.push({ label, codec, channelsLabel, language });
  }
  return badges;
}

function summarizeLanguage(
  lang: string,
  tracks: FileMediaTracksResponse | null | undefined,
): LanguageSubtitleSummary {
  const codeUpper = lang.toUpperCase();
  if (!tracks) {
    return {
      language: lang,
      codeUpper,
      hasEmbedded: false,
      embeddedCodec: null,
      hasSidecar: false,
      sidecarFormat: null,
      sidecarPath: null,
      sidecarProvider: null,
      hearingImpaired: false,
      forced: false,
      kind: 'missing',
      badgeText: `${codeUpper} —`,
    };
  }

  const embeddedProbe = tracks.probe.subtitle_tracks.filter(
    (sub) => normalizeSubtitleLang(sub.language) === lang,
  );
  const catalogForLang = tracks.subtitles.filter(
    (sub) => normalizeSubtitleLang(sub.language) === lang,
  );
  const embeddedCatalog = catalogForLang.filter(
    (sub) => sub.format.trim().toLowerCase() === 'embedded',
  );
  const sidecarCatalog = catalogForLang
    .filter((sub) => sub.format.trim().toLowerCase() !== 'embedded')
    .sort((a, b) => b.score - a.score || b.created_at - a.created_at);

  const hasEmbedded = embeddedProbe.length > 0 || embeddedCatalog.length > 0;
  const embeddedCodec = embeddedProbe[0]?.codec?.trim().toUpperCase() || null;

  const bestSidecar = sidecarCatalog[0] ?? null;
  const hasSidecar = bestSidecar !== null;
  const sidecarFormat = bestSidecar
    ? `.${bestSidecar.format.trim().replace(/^\./, '').toLowerCase()}`
    : null;

  const hearingImpaired =
    Boolean(bestSidecar?.hearing_impaired) ||
    embeddedProbe.some((t) => t.hearing_impaired) ||
    embeddedCatalog.some((t) => t.hearing_impaired);
  const forced =
    Boolean(bestSidecar?.forced) ||
    (embeddedProbe.length > 0 && embeddedProbe.every((t) => t.forced));

  let kind: LanguageSubtitleSummary['kind'] = 'missing';
  let badgeText = `${codeUpper} —`;
  if (hasEmbedded && hasSidecar && sidecarFormat) {
    kind = 'both';
    badgeText = `${codeUpper} EMB+${sidecarFormat}`;
  } else if (hasSidecar && sidecarFormat) {
    kind = 'sidecar';
    badgeText = `${codeUpper} ${sidecarFormat}`;
  } else if (hasEmbedded) {
    kind = 'embedded';
    badgeText = `${codeUpper} EMB`;
  }

  return {
    language: lang,
    codeUpper,
    hasEmbedded,
    embeddedCodec,
    hasSidecar,
    sidecarFormat,
    sidecarPath: bestSidecar?.path ?? null,
    sidecarProvider: bestSidecar?.provider ?? null,
    hearingImpaired,
    forced,
    kind,
    badgeText,
  };
}

/** Summarizes a `FileMediaTracksResponse` into technical stream & VI/EN subtitle pills. */
export function summarizeMediaTracks(
  tracks: FileMediaTracksResponse | null | undefined,
  fallbackQuality?: string | null,
): MediaTracksSummary {
  const videoTracks = tracks?.probe.video_tracks ?? [];
  const audioTracks = tracks?.probe.audio_tracks ?? [];
  const containerLabel = formatContainer(tracks?.probe.container, tracks?.relative_path);
  const resolution = classifyResolution(videoTracks, tracks?.quality_name ?? fallbackQuality);
  const videoCodec = normalizeVideoCodec(videoTracks[0]?.codec);
  const hdrBadge = deriveHdrBadge(videoTracks);
  const audioBadges = summarizeAudioTracks(audioTracks);

  const vi = summarizeLanguage('vi', tracks);
  const en = summarizeLanguage('en', tracks);

  const extraMap: Record<string, true> = {};
  if (tracks) {
    for (const sub of tracks.probe.subtitle_tracks) {
      const norm = normalizeSubtitleLang(sub.language);
      if (norm && norm !== 'vi' && norm !== 'en') extraMap[norm.toUpperCase()] = true;
    }
    for (const sub of tracks.subtitles) {
      const norm = normalizeSubtitleLang(sub.language);
      if (norm && norm !== 'vi' && norm !== 'en') extraMap[norm.toUpperCase()] = true;
    }
  }

  return {
    containerLabel,
    resolution,
    videoCodec,
    hdrBadge,
    audioBadges,
    vi,
    en,
    extraSubtitleLangs: Object.keys(extraMap).sort(),
  };
}

export class SubtitlesStore {
  /** Cached `GET /api/subtitles/file/:file_id` reports keyed by `file_id`. */
  tracksByFileId = $state<Record<number, FileMediaTracksResponse>>({});
  /** Per-file loading state for `loadFileTracks`. */
  loadingFiles = $state<Record<number, boolean>>({});
  /** Per-file error messages for `loadFileTracks`. */
  fileErrors = $state<Record<number, string>>({});

  /** Interactive candidate search state (`POST /api/subtitles/search`). */
  candidates = $state<SubtitleCandidateDto[]>([]);
  searching = $state(false);
  hasSearched = $state(false);
  searchError = $state<string | null>(null);

  /** Candidate sidecar download state (`POST /api/subtitles/download`). */
  downloadingKey = $state<string | null>(null);
  downloadError = $state<string | null>(null);
  downloadedByFileAndKey = $state<Record<string, SubtitleRecordDto>>({});

  /** 1-click auto-fetch state (`POST /api/subtitles/auto/:file_id`). */
  autoFetchingFiles = $state<Record<number, boolean>>({});
  autoFetchErrors = $state<Record<number, string>>({});
  lastAutoOutcomesByFileId = $state<Record<number, SubtitleEnsureOutcomeDto[]>>({});

  private inflightTracks: Record<number, Promise<FileMediaTracksResponse | null> | undefined> = {};
  private activeTrackLoads = 0;
  private trackLoadWaiters: Array<() => void> = [];

  getFileTracks(fileId: number | null | undefined): FileMediaTracksResponse | null {
    if (fileId == null || fileId <= 0) return null;
    return this.tracksByFileId[fileId] ?? null;
  }

  isFileLoading(fileId: number | null | undefined): boolean {
    if (fileId == null || fileId <= 0) return false;
    return Boolean(this.loadingFiles[fileId]);
  }

  getFileError(fileId: number | null | undefined): string | null {
    if (fileId == null || fileId <= 0) return null;
    return this.fileErrors[fileId] ?? null;
  }

  isAutoFetching(fileId: number | null | undefined): boolean {
    if (fileId == null || fileId <= 0) return false;
    return Boolean(this.autoFetchingFiles[fileId]);
  }

  getAutoFetchError(fileId: number | null | undefined): string | null {
    if (fileId == null || fileId <= 0) return null;
    return this.autoFetchErrors[fileId] ?? null;
  }

  getAutoOutcomes(fileId: number | null | undefined): SubtitleEnsureOutcomeDto[] {
    if (fileId == null || fileId <= 0) return [];
    return this.lastAutoOutcomesByFileId[fileId] ?? [];
  }

  isCandidateDownloaded(
    fileId: number | null | undefined,
    candidate: Pick<SubtitleCandidateDto, 'provider' | 'download_id' | 'language'>,
  ): boolean {
    if (fileId == null || fileId <= 0) return false;
    return Boolean(this.downloadedByFileAndKey[`${fileId}:${subtitleCandidateKey(candidate)}`]);
  }

  private async acquireTrackSlot(): Promise<void> {
    if (this.activeTrackLoads < MAX_CONCURRENT_TRACK_LOADS) {
      this.activeTrackLoads += 1;
      return;
    }
    await new Promise<void>((resolve) => {
      this.trackLoadWaiters.push(resolve);
    });
    this.activeTrackLoads += 1;
  }

  private releaseTrackSlot(): void {
    this.activeTrackLoads = Math.max(0, this.activeTrackLoads - 1);
    const next = this.trackLoadWaiters.shift();
    if (next) next();
  }

  private upsertCachedSubtitleRecord(fileId: number, record: SubtitleRecordDto): void {
    const existing = this.tracksByFileId[fileId];
    if (!existing) return;

    const normLang = normalizeSubtitleLang(record.language) ?? record.language;
    const normFormat = record.format.trim().toLowerCase();
    const filtered = existing.subtitles.filter((item) => {
      if (item.id === record.id) return false;
      const itemLang = normalizeSubtitleLang(item.language) ?? item.language;
      const itemFormat = item.format.trim().toLowerCase();
      // Sidecar writes overwrite `<stem>.<lang>.<ext>`, so replace same-language/same-format sidecars
      if (normFormat !== 'embedded' && itemLang === normLang && itemFormat === normFormat) {
        return false;
      }
      return true;
    });

    this.tracksByFileId = {
      ...this.tracksByFileId,
      [fileId]: {
        ...existing,
        subtitles: [...filtered, record],
      },
    };
  }

  /**
   * Fetches and caches probed media tracks & stored subtitles for `fileId`
   * (`GET /api/subtitles/file/:file_id`).
   */
  async loadFileTracks(
    fileId: number,
    options?: { force?: boolean },
  ): Promise<FileMediaTracksResponse | null> {
    if (!Number.isFinite(fileId) || fileId <= 0) return null;

    if (!options?.force && this.tracksByFileId[fileId]) {
      return this.tracksByFileId[fileId];
    }

    const inflight = this.inflightTracks[fileId];
    if (!options?.force && inflight) {
      return inflight;
    }

    this.loadingFiles = { ...this.loadingFiles, [fileId]: true };
    if (this.fileErrors[fileId]) {
      const nextErrors = { ...this.fileErrors };
      delete nextErrors[fileId];
      this.fileErrors = nextErrors;
    }

    const promise = (async (): Promise<FileMediaTracksResponse | null> => {
      await this.acquireTrackSlot();
      try {
        const response = await get<FileMediaTracksResponse>(`/api/subtitles/file/${fileId}`);
        this.tracksByFileId = {
          ...this.tracksByFileId,
          [fileId]: response,
        };
        return response;
      } catch (err) {
        const message =
          err instanceof Error ? err.message : 'Could not inspect media tracks for this file.';
        this.fileErrors = {
          ...this.fileErrors,
          [fileId]: message,
        };
        return null;
      } finally {
        this.releaseTrackSlot();
        delete this.inflightTracks[fileId];
        const nextLoading = { ...this.loadingFiles };
        delete nextLoading[fileId];
        this.loadingFiles = nextLoading;
      }
    })();

    this.inflightTracks[fileId] = promise;
    return promise;
  }

  /**
   * Searches ranked subtitle candidates across active providers (`POST /api/subtitles/search`).
   */
  async searchSubtitles(request: SubtitleSearchRequest): Promise<SubtitleCandidateDto[]> {
    this.searching = true;
    this.searchError = null;
    const languages =
      request.languages && request.languages.length > 0
        ? request.languages
        : [...DEFAULT_SUBTITLE_LANGUAGES];

    try {
      const payload: SubtitleSearchRequest = {
        ...request,
        languages,
      };
      const results = await post<SubtitleCandidateDto[]>('/api/subtitles/search', payload);
      this.candidates = results;
      this.hasSearched = true;
      return results;
    } catch (err) {
      this.searchError =
        err instanceof Error ? err.message : 'Subtitle search failed. Check provider connectivity.';
      this.candidates = [];
      this.hasSearched = true;
      return [];
    } finally {
      this.searching = false;
    }
  }

  /**
   * Downloads a subtitle candidate and writes `<video_stem>.<lang>.<ext>` sidecar
   * (`POST /api/subtitles/download`).
   */
  async downloadSubtitle(request: SubtitleDownloadRequest): Promise<SubtitleRecordDto | null> {
    const key = subtitleCandidateKey({
      provider: request.provider,
      download_id: request.download_id,
      language: request.language,
    });
    this.downloadingKey = key;
    this.downloadError = null;

    try {
      const record = await post<SubtitleRecordDto>('/api/subtitles/download', request);
      this.downloadedByFileAndKey = {
        ...this.downloadedByFileAndKey,
        [`${request.file_id}:${key}`]: record,
      };
      this.upsertCachedSubtitleRecord(request.file_id, record);
      return record;
    } catch (err) {
      this.downloadError =
        err instanceof Error ? err.message : 'Sidecar download failed. Try another candidate.';
      return null;
    } finally {
      this.downloadingKey = null;
    }
  }

  /**
   * Convenience wrapper downloading a `SubtitleCandidateDto` directly for `fileId`.
   */
  async downloadCandidate(
    fileId: number,
    candidate: SubtitleCandidateDto,
  ): Promise<SubtitleRecordDto | null> {
    return this.downloadSubtitle({
      file_id: fileId,
      provider: candidate.provider,
      download_id: candidate.download_id,
      language: candidate.language,
      hearing_impaired: candidate.hearing_impaired,
      release_name: candidate.release_name,
      format: candidate.format,
      forced: candidate.forced,
      download_count: candidate.download_count,
      hash_matched: candidate.hash_matched,
    });
  }

  /**
   * Runs 1-click embedded-first check + VI/EN auto-fetch (`POST /api/subtitles/auto/:file_id`).
   */
  async autoFetchForFile(
    fileId: number,
    request: SubtitleAutoRequest = {},
  ): Promise<SubtitleEnsureOutcomeDto[] | null> {
    if (!Number.isFinite(fileId) || fileId <= 0) return null;

    this.autoFetchingFiles = { ...this.autoFetchingFiles, [fileId]: true };
    if (this.autoFetchErrors[fileId]) {
      const nextErrors = { ...this.autoFetchErrors };
      delete nextErrors[fileId];
      this.autoFetchErrors = nextErrors;
    }

    try {
      const payload: SubtitleAutoRequest = {
        languages:
          request.languages && request.languages.length > 0
            ? request.languages
            : [...DEFAULT_SUBTITLE_LANGUAGES],
        force: request.force ?? false,
        include_hearing_impaired: request.include_hearing_impaired ?? false,
      };
      const outcomes = await post<SubtitleEnsureOutcomeDto[]>(
        `/api/subtitles/auto/${fileId}`,
        payload,
      );
      this.lastAutoOutcomesByFileId = {
        ...this.lastAutoOutcomesByFileId,
        [fileId]: outcomes,
      };

      for (const outcome of outcomes) {
        if (outcome.status === 'downloaded') {
          this.upsertCachedSubtitleRecord(fileId, {
            id: outcome.record_id,
            file_id: fileId,
            language: normalizeSubtitleLang(outcome.language) ?? outcome.language,
            format: outcome.format,
            path: outcome.path,
            provider: outcome.provider,
            score: outcome.score,
            hearing_impaired: Boolean(payload.include_hearing_impaired),
            forced: false,
            created_at: Date.now(),
          });
        }
      }

      return outcomes;
    } catch (err) {
      const message =
        err instanceof Error ? err.message : 'Auto-fetch failed. Try interactive search below.';
      this.autoFetchErrors = {
        ...this.autoFetchErrors,
        [fileId]: message,
      };
      return null;
    } finally {
      const nextFetching = { ...this.autoFetchingFiles };
      delete nextFetching[fileId];
      this.autoFetchingFiles = nextFetching;
    }
  }

  /** Clears transient modal search/download state when switching files or closing the modal. */
  clearSearchState(): void {
    this.candidates = [];
    this.searching = false;
    this.hasSearched = false;
    this.searchError = null;
    this.downloadingKey = null;
    this.downloadError = null;
  }

  /** Full store reset (used by unit tests and logout). */
  reset(): void {
    this.tracksByFileId = {};
    this.loadingFiles = {};
    this.fileErrors = {};
    this.candidates = [];
    this.searching = false;
    this.hasSearched = false;
    this.searchError = null;
    this.downloadingKey = null;
    this.downloadError = null;
    this.downloadedByFileAndKey = {};
    this.autoFetchingFiles = {};
    this.autoFetchErrors = {};
    this.lastAutoOutcomesByFileId = {};
    this.inflightTracks = {};
    this.activeTrackLoads = 0;
    this.trackLoadWaiters = [];
  }
}

export const subtitlesStore = new SubtitlesStore();
