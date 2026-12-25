import { describe, expect, it, vi, afterEach } from 'vitest';

import { configureClient, resetClient } from '$lib/api/client';
import { ApiError, errorFromResponse } from '$lib/api/errors';
import {
  approveDubbingBatch,
  approveJob,
  buildLlmTaskModelOptions,
  buildLlmTaskPreset,
  buildQuickRecoveryPayload,
  buildTtsModelOptions,
  cancelJob,
  classifyBatchPhase,
  classifySubtitleSearchError,
  cueDubAudioUrl,
  cueOriginalAudioUrl,
  deleteBatch,
  deleteJob,
  deleteSeriesPolicy,
  exportSrtUrl,
  exportVttUrl,
  extractRosterEntries,
  fetchDubbingCapabilities,
  fetchDubbingVoices,
  fetchLlmProviderModels,
  fetchTtsProviderModels,
  findConflictingActiveBatch,
  formatDeliveryStyleVi,
  formatDubbingApiError,
  formatPitchBucketVi,
  generateClientRequestId,
  getCapabilities,
  getJobDetail,
  getRuntimeSettings,
  getSeriesBible,
  getSeriesPolicy,
  isActionableReviewCue,
  isDubbedStatus,
  listJobs,
  listSeriesPolicies,
  mergeDynamicOptions,
  normalizeLlmModels,
  parseProbeStatusResponse,
  parseVoiceRecommendations,
  patchJobCues,
  pickPreferredEmbeddedSubtitle,
  planDubbingBatch,
  planSingleJob,
  putRuntimeSettings,
  putSeriesBible,
  reconcileDubbingJobTts,
  regenerateSeriesBible,
  remixJob,
  resynthCue,
  retryDubbingJob,
  retryJob,
  runQuickRecoveryAction,
  speakerAudioUrl,
  testLlmProvider,
  testTtsProvider,
  updateDubbingBatchCasting,
  updateJobCasting,
  upsertSeriesPolicy,
  voiceSampleUrl,
  wizardInferGenre,
} from './dubbing';

describe('dubbing api helpers', () => {
  afterEach(() => {
    resetClient();
  });

  it('classifies HTTP 503 subtitle timeout separately from empty results', () => {
    const timeoutErr = new ApiError('temporarily_unavailable', 'Podnapisi timeout', 503);
    const classified = classifySubtitleSearchError(timeoutErr);
    expect(classified.kind).toBe('provider_timeout');
    expect(classified.message).toContain('Podnapisi timeout');

    const badReq = new ApiError('invalid', 'Bad query', 422);
    expect(classifySubtitleSearchError(badReq).kind).toBe('error');

    const notFound = new ApiError('not_found', 'Subdl archive not found (HTTP 404)', 404);
    expect(classifySubtitleSearchError(notFound).kind).toBe('error');

    const authErr = new ApiError('auth_failed', 'Subdl download rejected (HTTP 403)', 401);
    expect(classifySubtitleSearchError(authErr).kind).toBe('error');
  });

  it('builds same-origin authenticated proxy URLs without api key or query token', () => {
    const audio = speakerAudioUrl('job_42', 'SPEAKER_00');
    expect(audio).toBe('/api/dubbing/jobs/job_42/speakers/SPEAKER_00.mp3');
    expect(audio).not.toContain('token=');
    expect(audio).not.toContain('192.168.1.200');
    expect(audio).not.toContain(':8787');

    expect(exportVttUrl('job_42', true)).toBe(
      '/api/dubbing/jobs/job_42/export.vtt?use_translated=true',
    );
    expect(exportSrtUrl('job_42', false)).toBe(
      '/api/dubbing/jobs/job_42/export.srt?use_translated=false',
    );
  });

  it('requires client_request_id and keeps safe output_policy defaults', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ batch_id: 'b1' }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    configureClient({ fetch: fetchMock });

    expect(() =>
      planDubbingBatch({
        scope: 'episode',
        scope_ref: 'ep:1789',
        title: 'Peppa Pig S03E01',
        client_request_id: '   ',
        items: [],
        options: {
          voice_mode: 'multi_voice',
          mix_mode: 'demucs',
          publish_mode: 'auto',
          enable_asr: true,
          target_language: 'vi',
          review_mode: 'exceptions_only',
          enable_emotion_director: true,
          unknown_fallback_policy: { mode: 'fallback_voice', voice_id: 'v1' },
          output_policy: {
            mode: 'new_file',
            keep_background: true,
            embed_subtitles: true,
            auto_publish: true,
          },
        },
      }),
    ).toThrow(/client_request_id/);

    const reqId = generateClientRequestId('tv:58:s03e01', 'rev_abc');
    expect(reqId).toContain('flasharr_');

    await planDubbingBatch({
      scope: 'episode',
      scope_ref: 'tv:58:s03e01',
      title: 'Peppa Pig S03E01',
      client_request_id: reqId,
      items: [],
      options: {
        voice_mode: 'multi_voice',
        mix_mode: 'demucs',
        publish_mode: 'auto',
        enable_asr: true,
        target_language: 'vi',
        review_mode: 'exceptions_only',
        enable_emotion_director: true,
        unknown_fallback_policy: { mode: 'hold' },
        output_policy: {
          mode: 'new_file',
          keep_background: true,
          embed_subtitles: true,
          auto_publish: true,
        },
      },
    });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    const body = JSON.parse(String(init.body));
    expect(body.client_request_id).toBe(reqId);
    expect(body.options.publish_mode).toBe('auto');
    expect(body.options.model).toBeUndefined();
    expect(body.options.enable_emotion_director).toBe(true);
    expect(body.options.output_policy.mode).toBe('new_file');
    expect(body.options.output_policy.auto_publish).toBe(true);
  });

  it('detects conflicting active batches by scope or overlapping file and ignores terminal batches', () => {
    const context = {
      scope: 'episode' as const,
      scope_ref: 'ep:1789',
      title: 'Show S01E01',
      items: [
        {
          library_file_id: 1789,
          label: 'S01E01',
          media_type: 'episode' as const,
          canonical_path: '/data/media/tv/Show/S01E01.mkv',
          audio_tracks: [],
          subtitle_tracks: [],
        },
      ],
    };

    const batches = [
      { id: 'b-done', scope: 'episode', scope_ref: 'ep:1789', status: 'completed', jobs: [] },
      { id: 'b-cancel', scope: 'episode', scope_ref: 'ep:1789', status: 'cancelled', jobs: [] },
      { id: 'b-fail', scope: 'episode', scope_ref: 'ep:1789', status: 'failed', jobs: [] },
      {
        id: 'b-season',
        scope: 'season',
        scope_ref: 'tv:58:s01',
        status: 'running',
        jobs: [
          {
            id: 'j-1',
            file_id: '9999',
            canonical_path: '/data/media/tv/Show/S01E01.mkv',
            status: 'diarizing',
          },
        ],
      },
    ];

    expect(findConflictingActiveBatch(batches, context)?.id).toBe('b-season');
    expect(findConflictingActiveBatch(batches.slice(0, 3), context)).toBeNull();
  });

  it('classifies Dubarr batch phases and calls PUT /api/dubbing/batches/:id/casting', async () => {
    expect(
      classifyBatchPhase({ status: 'preparing', jobs: [{ id: 'j1', status: 'demucs' }] }),
    ).toBe('preparing');
    expect(
      classifyBatchPhase({ status: 'running', jobs: [{ id: 'j1', status: 'needs_gpu' }] }),
    ).toBe('preparing');
    expect(
      classifyBatchPhase({
        status: 'awaiting_approval',
        jobs: [{ id: 'j1', status: 'awaiting_approval' }],
      }),
    ).toBe('review');
    expect(
      classifyBatchPhase({ status: 'running', jobs: [{ id: 'j1', status: 'synthesizing' }] }),
    ).toBe('running');
    expect(
      classifyBatchPhase({ status: 'completed', jobs: [{ id: 'j1', status: 'published' }] }),
    ).toBe('completed');
    expect(
      classifyBatchPhase(
        { status: 'running', jobs: [{ id: 'j1', status: 'preparing' }] },
        { j1: { status: 'needs_tts_reconciliation', event_type: 'job.needs_tts_reconciliation' } },
      ),
    ).toBe('review');
    expect(
      classifyBatchPhase(
        { status: 'completed', jobs: [{ id: 'j1', status: 'published' }, { id: 'j2', status: 'needs_media_recheck' }] },
      ),
    ).toBe('review');
    expect(
      classifyBatchPhase(
        { status: 'completed', jobs: [{ id: 'j1', status: 'published' }, { id: 'j2', status: 'needs_publish_recheck' }] },
      ),
    ).toBe('review');
    expect(classifyBatchPhase({ status: 'failed', jobs: [{ id: 'j1', status: 'failed' }] })).toBe(
      'failed',
    );
    expect(
      classifyBatchPhase({ status: 'cancelled', jobs: [{ id: 'j1', status: 'cancelled' }] }),
    ).toBe('cancelled');

    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ id: 'b1' }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    configureClient({ fetch: fetchMock });

    await updateDubbingBatchCasting('b1', {
      job_id: 'j1',
      voice_mode: 'multi_voice',
      assignments: { SPEAKER_00: { provider: 'vibi', voice_id: 'v_1' } },
    });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/dubbing/batches/b1/casting');
    expect(init.method).toBe('PUT');
  });

  it('extracts roster entries from Dubarr nested roster.characters and flat shapes keeping appearance_verified=false', () => {
    const nested = extractRosterEntries({
      scope_key: 'tmdb:tv:115785:s01',
      roster: {
        scope_key: 'tmdb:tv:115785:s01',
        appearance_verified: false,
        characters: [
          { character_id: 'chr_1', character_name: 'Chi', appearance_verified: true },
          { character_id: 'chr_2', character_name: 'Yohei', appearance_verified: false },
        ],
      },
    });
    expect(nested).toHaveLength(2);
    expect(nested.every((c) => c.appearance_verified === false)).toBe(true);

    const flat = extractRosterEntries({
      scope_key: 'tmdb:tv:1',
      characters: [
        { character_id: 'chr_3', character_name: 'Narrator', appearance_verified: true },
      ],
    });
    expect(flat).toHaveLength(1);
    expect(flat[0].appearance_verified).toBe(false);

    expect(extractRosterEntries(null)).toEqual([]);
  });

  it('builds same-origin voiceSampleUrl, parses v2.2 recommendations, and prefers VI/EN SDH over GER subtitles', () => {
    const sample = voiceSampleUrl('voice_123', 'vibi');
    expect(sample).toBe('/api/dubbing/voices/voice_123/sample.mp3?provider=vibi');
    expect(sample).not.toContain('token=');
    expect(sample).not.toContain(':8787');

    const recs = parseVoiceRecommendations({
      job_id: 'job_1',
      provider: 'vibi',
      recommendations: {
        SPEAKER_00: {
          profile: {
            median_f0_hz: 421.17,
            pitch_bucket: 'high_child_or_bright_female',
            delivery_style: 'energetic_playful',
          },
          recommended_top1: {
            voice_id: 'v_chi',
            name: 'Linh',
            gender: 'female',
            score: 0.92,
            reasons: ['high pitch match'],
          },
          candidates: [
            { voice_id: 'v_chi', name: 'Linh', score: 0.92 },
            { voice_id: 'v_alt', name: 'Mai', score: 0.8 },
          ],
          acoustic_estimate_only: true,
        },
      },
    });
    expect(recs.SPEAKER_00.recommended_top1?.voice_id).toBe('v_chi');
    expect(recs.SPEAKER_00.profile?.median_f0_hz).toBeCloseTo(421.17);
    expect(formatPitchBucketVi(recs.SPEAKER_00.profile?.pitch_bucket)).toBe(
      'Bright Female / Child',
    );
    expect(formatDeliveryStyleVi(recs.SPEAKER_00.profile?.delivery_style)).toBe(
      'Energetic · Playful',
    );

    const picked = pickPreferredEmbeddedSubtitle([
      { index: 6, codec: 'subrip', language: 'ger', title: 'German' },
      { index: 7, codec: 'subrip', language: 'eng', title: 'English' },
      { index: 8, codec: 'subrip', language: 'eng', title: 'English SDH', hearing_impaired: true },
      { index: 9, codec: 'hdmv_pgs_subtitle', language: 'vie', title: 'Vietnamese PGS' },
    ]);
    expect(picked?.langGroup).toBe('en');
    expect(picked?.track.index).toBe(8);

    const pickedVi = pickPreferredEmbeddedSubtitle([
      { index: 6, codec: 'subrip', language: 'ger' },
      { index: 7, codec: 'subrip', language: 'vie' },
    ]);
    expect(pickedVi?.langGroup).toBe('vi');
    expect(pickedVi?.track.index).toBe(7);
  });

  it('filters actionable acoustic/structural review cues from SDH-tag-missing cues', () => {
    expect(
      isActionableReviewCue({
        cue_id: 1,
        speaker_cluster: 'SPEAKER_00',
        assignment_status: 'unknown',
        multi_turn: false,
      }),
    ).toBe(false);
    expect(
      isActionableReviewCue({
        cue_id: 2,
        speaker_cluster: 'UNKNOWN',
        assignment_status: 'unknown',
      }),
    ).toBe(true);
    expect(
      isActionableReviewCue({
        cue_id: 3,
        speaker_cluster: 'SPEAKER_01',
        assignment_status: 'ambiguous',
      }),
    ).toBe(true);
    expect(
      isActionableReviewCue({
        cue_id: 4,
        speaker_cluster: 'SPEAKER_02',
        assignment_status: 'overlap',
      }),
    ).toBe(true);
    expect(
      isActionableReviewCue({
        cue_id: 5,
        speaker_cluster: 'SPEAKER_00',
        assignment_status: 'unknown',
        multi_turn: true,
      }),
    ).toBe(true);
  });

  it('forwards acknowledge_recheck in approveDubbingBatch body', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ id: 'b1', status: 'approved' }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    configureClient({ fetch: fetchMock });

    await approveDubbingBatch('b1', { acknowledge_recheck: true });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/dubbing/batches/b1/approve');
    expect(init.method).toBe('POST');
    expect(JSON.parse(String(init.body))).toEqual({ acknowledge_recheck: true });
  });

  it('extracts FastAPI detail messages in errorFromResponse while keeping HTML generic', async () => {
    const fastapiErr = await errorFromResponse(
      new Response(JSON.stringify({ detail: 'Selected TTS provider API key is not configured' }), {
        status: 400,
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    expect(fastapiErr.status).toBe(400);
    expect(fastapiErr.message).toBe('Selected TTS provider API key is not configured');

    const htmlErr = await errorFromResponse(
      new Response('<html>Bad Gateway</html>', {
        status: 502,
        statusText: 'Bad Gateway',
        headers: { 'Content-Type': 'text/html' },
      }),
    );
    expect(htmlErr.message).toBe('The server answered HTTP 502 Bad Gateway.');

    const pydanticErr = await errorFromResponse(
      new Response(
        JSON.stringify({
          detail: [
            { loc: ['body', 'scope_ref'], msg: 'Extra inputs are not permitted' },
            { loc: ['body', 'title'], msg: 'Extra inputs are not permitted' },
          ],
        }),
        { status: 422, headers: { 'Content-Type': 'application/json' } },
      ),
    );
    expect(pydanticErr.status).toBe(422);
    expect(pydanticErr.message).toBe(
      'body.scope_ref: Extra inputs are not permitted; body.title: Extra inputs are not permitted',
    );
  });

  it('parses Dubarr dict probe-status response for MKV, sidecar MKA, and undubbed files', () => {
    const parsed = parseProbeStatusResponse({
      results: {
        '/data/media/tv/Chi/S01E03.mkv': {
          canonical_path: '/data/media/tv/Chi/S01E03.mkv',
          exists: true,
          st_nlink: 1,
          has_managed_mkv_track: true,
          has_managed_sidecar_mka: false,
          has_vi_mka: false,
          has_vi_sub: false,
        },
        '/data/media/tv/Chi/S01E04.mkv': {
          canonical_path: '/data/media/tv/Chi/S01E04.mkv',
          exists: true,
          st_nlink: 2,
          has_managed_mkv_track: false,
          has_managed_sidecar_mka: true,
          has_vi_mka: true,
        },
        '/data/media/tv/Chi/S01E05.mkv': {
          canonical_path: '/data/media/tv/Chi/S01E05.mkv',
          exists: true,
          st_nlink: 1,
          has_managed_mkv_track: false,
          has_managed_sidecar_mka: false,
          has_vi_mka: false,
        },
      },
    });

    expect(parsed['/data/media/tv/Chi/S01E03.mkv'].status).toBe('dubbed_mkv');
    expect(parsed['/data/media/tv/Chi/S01E03.mkv'].hasManagedMkvTrack).toBe(true);
    expect(parsed['/data/media/tv/Chi/S01E04.mkv'].status).toBe('dubbed_sidecar');
    expect(parsed['/data/media/tv/Chi/S01E04.mkv'].stNlink).toBe(2);
    expect(parsed['/data/media/tv/Chi/S01E05.mkv'].status).toBe('none');
    expect(isDubbedStatus('dubbed_mkv')).toBe(true);
    expect(isDubbedStatus('dubbed_sidecar')).toBe(true);
    expect(isDubbedStatus('processing')).toBe(false);
    expect(isDubbedStatus('none')).toBe(false);
  });

  it('calls all 15 V3 management BFF endpoints with correct methods, paths, and schemas', async () => {
    const calls: Array<{ url: string; method: string; body: unknown }> = [];
    const fetchMock = vi
      .fn()
      .mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
        calls.push({
          url: String(input),
          method: init?.method ?? 'GET',
          body: init?.body ? JSON.parse(String(init.body)) : undefined,
        });
        return new Response(JSON.stringify({ ok: true }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      });
    configureClient({ fetch: fetchMock });

    await getCapabilities();
    await getRuntimeSettings();
    await putRuntimeSettings({ default_enable_asr: true, clear_vibi_api_key: true });
    await listJobs({ status: 'failed', batch_id: 'b1', limit: 15 });
    await planSingleJob({ canonical_path: '/data/media/a.mkv' });
    await getJobDetail('job_1');
    await updateJobCasting('job_1', { assignments: { SPEAKER_00: 'v1' } });
    await approveJob('job_1', { acknowledge_recheck: true });
    await cancelJob('job_1');
    await retryJob('job_1', { phase: 'transcribing', enable_asr: true });
    await deleteJob('job_1');
    await deleteBatch('b1');
    await patchJobCues('job_1', {
      cue_id: 12,
      character_name: 'Bandit',
      translated_text: 'Let us go!',
      verified_by: 'user',
    });
    await resynthCue('job_1', 12, {
      character_name: 'Bandit',
      text: 'Let us go!',
      remix_and_publish: false,
    });

    expect(calls[0]).toMatchObject({ method: 'GET', url: '/api/dubbing/capabilities' });
    expect(calls[1]).toMatchObject({ method: 'GET', url: '/api/dubbing/runtime-settings' });
    expect(calls[2]).toMatchObject({
      method: 'PUT',
      url: '/api/dubbing/runtime-settings',
      body: { default_enable_asr: true, clear_vibi_api_key: true },
    });
    expect(calls[3]).toMatchObject({
      method: 'GET',
      url: '/api/dubbing/jobs?status=failed&batch_id=b1&limit=15',
    });
    expect(calls[4]).toMatchObject({ method: 'POST', url: '/api/dubbing/jobs/plan' });
    expect(calls[5]).toMatchObject({ method: 'GET', url: '/api/dubbing/jobs/job_1' });
    expect(calls[6]).toMatchObject({ method: 'PUT', url: '/api/dubbing/jobs/job_1/casting' });
    expect(calls[7]).toMatchObject({ method: 'POST', url: '/api/dubbing/jobs/job_1/approve' });
    expect(calls[8]).toMatchObject({ method: 'POST', url: '/api/dubbing/jobs/job_1/cancel' });
    expect(calls[9]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/jobs/job_1/retry?phase=transcribing&enable_asr=true',
    });
    expect(calls[10]).toMatchObject({ method: 'DELETE', url: '/api/dubbing/jobs/job_1' });
    expect(calls[11]).toMatchObject({ method: 'DELETE', url: '/api/dubbing/batches/b1' });
    expect(calls[12]).toMatchObject({
      method: 'PATCH',
      url: '/api/dubbing/jobs/job_1/cues',
      body: {
        cue_id: 12,
        character_name: 'Bandit',
        translated_text: 'Let us go!',
        verified_by: 'user',
      },
    });
    expect(calls[13]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/jobs/job_1/cues/12/resynth',
      body: {
        character_name: 'Bandit',
        voice_id: null,
        text: 'Let us go!',
        dry_run: null,
        remix_and_publish: false,
      },
    });
    expect('translated_text' in (calls[13].body as Record<string, unknown>)).toBe(false);

    expect(cueOriginalAudioUrl('job_1', 12)).toBe('/api/dubbing/jobs/job_1/cues/12/original.wav');
    expect(cueDubAudioUrl('job_1', 12, 99)).toBe('/api/dubbing/jobs/job_1/cues/12/dub.wav?v=99');
    expect(cueOriginalAudioUrl('job_1', 12)).not.toContain('token=');
  });

  it('omits enable_asr and whisper_model in planDubbingBatch when inheriting Dubarr defaults', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ batch_id: 'b2' }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    configureClient({ fetch: fetchMock });

    await planDubbingBatch({
      scope: 'movie',
      scope_ref: 'movie:7',
      title: 'Test Movie',
      client_request_id: 'req-inherit',
      items: [],
      options: {
        voice_mode: 'multi_voice',
        mix_mode: 'demucs',
        publish_mode: 'auto',
        target_language: 'vi',
        review_mode: 'exceptions_only',
        unknown_fallback_policy: { mode: 'fallback_voice' },
        output_policy: {
          mode: 'new_file',
          keep_background: true,
          embed_subtitles: true,
          auto_publish: true,
        },
      },
    });
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    const body = JSON.parse(String(init.body));
    expect('enable_asr' in body.options).toBe(false);
    expect('enable_asr_explicit' in body.options).toBe(false);
    expect('whisper_model' in body.options).toBe(false);
    expect('whisper_model_explicit' in body.options).toBe(false);
  });

  it('formats standard Dubarr HTTP errors cleanly (401, 402, 409, 422, 424)', () => {
    expect(formatDubbingApiError(new ApiError('auth_failed', '', 401))).toMatch(/API key/i);
    expect(formatDubbingApiError(new ApiError('unexpected_response', 'Cap reached', 402))).toBe(
      'Cap reached',
    );
    expect(formatDubbingApiError(new ApiError('conflict', 'Job active', 409))).toBe('Job active');
    expect(formatDubbingApiError(new ApiError('invalid', 'Bad enum', 422))).toBe('Bad enum');
    expect(formatDubbingApiError(new ApiError('unavailable', 'Upstream down', 424))).toBe(
      'Upstream down',
    );
  });

  it('forwards Dubarr V4.3.0 approve strategies, policy settings, plan overrides, and providerless voices query', async () => {
    const calls: Array<{ url: string; method: string; body: unknown }> = [];
    const fetchMock = vi
      .fn()
      .mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
        calls.push({
          url: String(input),
          method: init?.method ?? 'GET',
          body: init?.body ? JSON.parse(String(init.body)) : undefined,
        });
        return new Response(
          JSON.stringify({ ok: true, approved_job_ids: ['j1'], skipped_jobs: [] }),
          {
            status: 200,
            headers: { 'Content-Type': 'application/json' },
          },
        );
      });
    configureClient({ fetch: fetchMock });

    await approveJob('j1', {
      strategy: 'recommended_fallback',
      fallback_voice_id: '   ',
      fallback_voice_name: '',
      acknowledge_recheck: true,
    });
    await approveJob('j1', {
      strategy: 'keep_original',
      acknowledge_recheck: true,
    });
    await approveDubbingBatch('b1', {
      strategy: 'recommended_fallback',
      fallback_voice_id: 'v_1',
      fallback_voice_name: 'Minh Tuan',
      acknowledge_recheck: true,
    });
    await putRuntimeSettings({
      unknown_auto_fallback_threshold_pct: 12.5,
      unknown_fallback_strategy: 'recommended_voice',
    });
    await planDubbingBatch({
      scope: 'season',
      scope_ref: 'tv:7:s01',
      title: 'Show S01',
      client_request_id: 'req-v43',
      items: [],
      options: {
        voice_mode: 'multi_voice',
        mix_mode: 'demucs',
        publish_mode: 'auto',
        target_language: 'vi',
        review_mode: 'exceptions_only',
        unknown_fallback_policy: { mode: 'fallback_voice' },
        unknown_auto_fallback_threshold_pct: 0,
        unknown_fallback_strategy: 'always_pause',
        output_policy: {
          mode: 'new_file',
          keep_background: true,
          embed_subtitles: true,
          auto_publish: true,
        },
      },
    });
    await fetchDubbingVoices({ page_size: 60 });

    expect(calls[0]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/jobs/j1/approve',
      body: { strategy: 'recommended_fallback', acknowledge_recheck: true },
    });
    expect(calls[1]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/jobs/j1/approve',
      body: { strategy: 'keep_original', acknowledge_recheck: true },
    });
    expect(calls[2]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/batches/b1/approve',
      body: {
        strategy: 'recommended_fallback',
        fallback_voice_id: 'v_1',
        fallback_voice_name: 'Minh Tuan',
        acknowledge_recheck: true,
      },
    });
    expect(calls[3]).toMatchObject({
      method: 'PUT',
      url: '/api/dubbing/runtime-settings',
      body: {
        unknown_auto_fallback_threshold_pct: 12.5,
        unknown_fallback_strategy: 'recommended_voice',
      },
    });
    expect((calls[4].body as { options: Record<string, unknown> }).options).toMatchObject({
      unknown_auto_fallback_threshold_pct: 0,
      unknown_fallback_strategy: 'always_pause',
    });
    expect(calls[5]).toMatchObject({
      method: 'GET',
      url: '/api/dubbing/voices?page=1&page_size=60',
    });
  });

  it('calls Dubarr V4.4 series-policies CRUD, runtime intro/outro settings, and batch plan overrides', async () => {
    const calls: Array<{ url: string; method: string; body: unknown }> = [];
    const fetchMock = vi
      .fn()
      .mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
        calls.push({
          url: String(input),
          method: init?.method ?? 'GET',
          body: init?.body ? JSON.parse(String(init.body)) : undefined,
        });
        return new Response(JSON.stringify({ ok: true, series_policies: {} }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      });
    configureClient({ fetch: fetchMock });

    await listSeriesPolicies();
    await getSeriesPolicy('tmdb:tv:12225');
    await upsertSeriesPolicy('tmdb:tv:12225', {
      intro_outro_policy: 'skip_intro_outro',
      intro_window: [0, 85000],
      outro_window: [1260000, 1345000],
      enable_segment_db_lookup: true,
    });
    await deleteSeriesPolicy('tmdb:tv:12225');
    await putRuntimeSettings({
      default_intro_outro_policy: 'skip_outro_only',
      enable_segment_db_lookup: false,
    });
    await planDubbingBatch({
      scope: 'season',
      scope_ref: 'tv:7:s01',
      title: 'Show S01',
      client_request_id: 'req-v44',
      items: [
        {
          file_id: '10',
          path: '/data/media/tv/Show/S01E01.mkv',
          label: 'S01E01',
          media_type: 'episode',
          library_file_id: 10,
          imdb_id: 'tt0436992',
          intro_outro_policy: 'skip_intro_outro',
          intro_window: [0, 85000],
        },
      ],
      options: {
        voice_mode: 'multi_voice',
        mix_mode: 'demucs',
        publish_mode: 'auto',
        target_language: 'vi',
        review_mode: 'exceptions_only',
        unknown_fallback_policy: { mode: 'fallback_voice' },
        intro_outro_policy: 'skip_outro_only',
        enable_segment_db_lookup: true,
        intro_window: [0, 80000],
        outro_window: [1250000, 1330000],
        output_policy: {
          mode: 'new_file',
          keep_background: true,
          embed_subtitles: true,
          auto_publish: true,
        },
      },
    });

    expect(calls[0]).toMatchObject({ method: 'GET', url: '/api/dubbing/series-policies' });
    expect(calls[1]).toMatchObject({
      method: 'GET',
      url: '/api/dubbing/series-policies/tmdb%3Atv%3A12225',
    });
    expect(calls[2]).toMatchObject({
      method: 'PUT',
      url: '/api/dubbing/series-policies/tmdb%3Atv%3A12225',
      body: {
        intro_outro_policy: 'skip_intro_outro',
        intro_window: [0, 85000],
        outro_window: [1260000, 1345000],
        enable_segment_db_lookup: true,
      },
    });
    expect(calls[3]).toMatchObject({
      method: 'DELETE',
      url: '/api/dubbing/series-policies/tmdb%3Atv%3A12225',
    });
    expect(calls[4]).toMatchObject({
      method: 'PUT',
      url: '/api/dubbing/runtime-settings',
      body: {
        default_intro_outro_policy: 'skip_outro_only',
        enable_segment_db_lookup: false,
      },
    });
    const planBody = calls[5].body as {
      items: Array<Record<string, unknown>>;
      options: Record<string, unknown>;
    };
    expect(planBody.items[0]).toMatchObject({
      imdb_id: 'tt0436992',
      intro_outro_policy: 'skip_intro_outro',
      intro_window: [0, 85000],
    });
    expect(planBody.options).toMatchObject({
      intro_outro_policy: 'skip_outro_only',
      enable_segment_db_lookup: true,
      intro_window: [0, 80000],
      outro_window: [1250000, 1330000],
    });
  });

  it('supports thin planDubbingBatch payload without hardcoded Dubarr pipeline fields', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ batch_id: 'b-thin' }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    configureClient({ fetch: fetchMock });

    await planDubbingBatch({
      scope: 'movie',
      scope_ref: 'movie:42',
      title: 'Thin Movie',
      client_request_id: 'req-thin-v501',
      items: [],
      options: {
        publish_mode: 'auto',
        output_policy: {
          mode: 'new_file',
          keep_background: true,
          embed_subtitles: true,
          auto_publish: true,
        },
      },
    });

    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    const body = JSON.parse(String(init.body));
    expect(body.options).toEqual({
      publish_mode: 'auto',
      output_policy: {
        mode: 'new_file',
        keep_background: true,
        embed_subtitles: true,
        auto_publish: true,
      },
    });
    for (const forbidden of [
      'voice_mode',
      'mix_mode',
      'target_language',
      'model',
      'enable_emotion_director',
      'unknown_fallback_policy',
      'voice_mapping_revision',
    ]) {
      expect(forbidden in body.options).toBe(false);
    }
  });

  it('merges dynamic capability options, builds TTS model options with credit multipliers, and fetches capabilities', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ tts_models: ['eleven_v3', 'eleven_v4'] }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    configureClient({ fetch: fetchMock });

    const caps = await fetchDubbingCapabilities();
    expect(caps.tts_models).toEqual(['eleven_v3', 'eleven_v4']);
    expect(fetchMock).toHaveBeenCalledWith(
      '/api/dubbing/capabilities',
      expect.objectContaining({ method: 'GET' }),
    );

    const dynamicProviders = mergeDynamicOptions(
      ['9router', { id: 'custom_tts', label: 'Custom TTS', description: 'Future engine' }],
      'legacy_provider',
      { '9router': { label: '9Router', sub: 'Unified gateway' } },
    );
    expect(dynamicProviders).toEqual([
      { value: '9router', label: '9Router', sub: 'Unified gateway' },
      { value: 'custom_tts', label: 'Custom TTS', sub: 'Future engine' },
      { value: 'legacy_provider', label: 'legacy_provider' },
    ]);

    const models = buildTtsModelOptions(
      { tts_models: ['eleven_v3', 'eleven_v4', 'eleven_v4_turbo'] },
      {
        budget: {
          credit_multipliers: {
            eleven_v3: 1,
            eleven_v4: 1.25,
            eleven_v4_turbo: 0.5,
            eleven_flash_v2_5: 0.5,
          },
        },
      },
      'eleven_v5_preview',
      {
        eleven_v3: { label: 'eleven_v3', sub: 'Expressive' },
        eleven_flash_v2_5: { label: 'eleven_flash_v2_5', sub: 'Fast' },
      },
    );
    expect(models).toEqual([
      { value: 'eleven_v3', label: 'eleven_v3', sub: 'Expressive · 1x credits' },
      { value: 'eleven_v4', label: 'eleven_v4', sub: '1.25x credits' },
      { value: 'eleven_v4_turbo', label: 'eleven_v4_turbo', sub: '0.5x credits' },
      { value: 'eleven_flash_v2_5', label: 'eleven_flash_v2_5', sub: 'Fast · 0.5x credits' },
      { value: 'eleven_v5_preview', label: 'eleven_v5_preview' },
    ]);
  });

  it('sends v6.2.0 runtime settings fields, strips legacy forbidden keys, and handles BYOK flags cleanly', async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ ok: true }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    configureClient({ fetch: fetchMock });

    await putRuntimeSettings({
      tts_provider: '9router',
      nine_router_url: 'http://192.168.1.200:20128/v1',
      nine_router_api_key: 'sk-test-new',
      clear_vibi_api_key: true,
      vibi_spending_mode: 'capped',
      llm_provider: 'openai_compat',
      llm_base_url: 'http://192.168.1.200:20128/v1',
      llm_api_key: 'sk-llm-new',
      llm_task_models: { vlm_scene: 'Standard' },
      asr_backend_policy: 'whisper_only',
      separation_mode: '3stem_roformer_bandit',
      speaker_encoder_backend: 'eres2netv2',
      preferred_vi_accent: 'southern',
      enable_sensevoice_ser: true,
      enable_seed_vc: false,
      seed_vc_diffusion_steps: 20,
      enable_flashsr_48k: false,
      enable_acoustic_transfer: false,
      enable_per_cluster_unknown_donor: true,
      enable_broadcast_mix: true,
      gpu_min_vram_seedvc_mb: 5000,
      published_scratch_ttl_hours: 48,
      publisher_url: 'http://192.168.1.112:8788',
      flasharr_url: 'http://192.168.1.112:8686',
      // Verify defensive stripping of legacy v6.2.0 forbidden keys.
      ...({
        nine_router_model: 'legacy',
        vlm_director_model: 'legacy',
        upgrade_legacy_flash_model: true,
        clef_verifier_model: 'legacy',
        clef_verifier_enabled: true,
        enable_asr_explicit: true,
        whisper_model_explicit: true,
      } as Record<string, unknown>),
    });

    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    const parsed = JSON.parse(String(init.body)) as Record<string, unknown>;
    expect(parsed).toEqual({
      tts_provider: '9router',
      nine_router_url: 'http://192.168.1.200:20128/v1',
      nine_router_api_key: 'sk-test-new',
      clear_vibi_api_key: true,
      vibi_spending_mode: 'capped',
      llm_provider: 'openai_compat',
      llm_base_url: 'http://192.168.1.200:20128/v1',
      llm_api_key: 'sk-llm-new',
      llm_task_models: { vlm_scene: 'Standard' },
      asr_backend_policy: 'whisper_only',
      separation_mode: '3stem_roformer_bandit',
      speaker_encoder_backend: 'eres2netv2',
      preferred_vi_accent: 'southern',
      enable_sensevoice_ser: true,
      enable_seed_vc: false,
      seed_vc_diffusion_steps: 20,
      enable_flashsr_48k: false,
      enable_acoustic_transfer: false,
      enable_per_cluster_unknown_donor: true,
      enable_broadcast_mix: true,
      gpu_min_vram_seedvc_mb: 5000,
      published_scratch_ttl_hours: 48,
      publisher_url: 'http://192.168.1.112:8788',
      flasharr_url: 'http://192.168.1.112:8686',
    });
    for (const forbidden of [
      'nine_router_model',
      'vlm_director_model',
      'upgrade_legacy_flash_model',
      'clef_verifier_model',
      'clef_verifier_enabled',
      'enable_asr_explicit',
      'whisper_model_explicit',
    ]) {
      expect(forbidden in parsed).toBe(false);
    }
  });

  it('calls Dubarr v6.1.3 provider, series-bible (including exists:false), and remix endpoints', async () => {
    const calls: Array<{ url: string; method: string; body: unknown }> = [];
    const fetchMock = vi
      .fn()
      .mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        calls.push({
          url,
          method: init?.method ?? 'GET',
          body: init?.body ? JSON.parse(String(init.body)) : undefined,
        });
        if (url.includes('/series-bible/') && (!init?.method || init.method === 'GET')) {
          return new Response(JSON.stringify({ exists: false, scope_key: 'tmdb:tv:123' }), {
            status: 200,
            headers: { 'Content-Type': 'application/json' },
          });
        }
        return new Response(JSON.stringify({ ok: true }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      });
    configureClient({ fetch: fetchMock });

    await fetchLlmProviderModels({ refresh: true });
    await testLlmProvider({ llm_provider: 'ollama', llm_base_url: 'http://localhost:11434' });
    await fetchTtsProviderModels({ refresh: true });
    await testTtsProvider({});
    const bibleCheck = await getSeriesBible('tmdb:tv:123');
    expect(bibleCheck.exists).toBe(false);
    await putSeriesBible('tmdb:tv:123', {
      scope_level: 'series',
      title: 'Sample Show',
      tone_style: 'warm family',
      style_genre: 'preschool_kids',
      honorific_hint: 'bố/mẹ - con',
      locked_by_user: true,
      force_overwrite_locked: false,
    });
    await regenerateSeriesBible('tmdb:tv:123', {
      style_genre: 'preschool_kids',
      honorific_hint: 'bố/mẹ - con',
      force_overwrite_locked: false,
    });
    await remixJob('job_99', { mix_mode: 'broadcast_v5' });
    await wizardInferGenre({
      title: 'Sample Donghua',
      genres: ['Animation', 'Fantasy'],
      original_language: 'zh',
      origin_country: ['CN'],
      content_rating: 'TV-14',
      keywords: ['cultivation'],
    });

    expect(calls[0]).toMatchObject({
      method: 'GET',
      url: '/api/dubbing/providers/llm/models?refresh=true',
    });
    expect(calls[1]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/providers/llm/test',
    });
    expect(calls[2]).toMatchObject({
      method: 'GET',
      url: '/api/dubbing/providers/tts/models?refresh=true',
    });
    expect(calls[3]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/providers/tts/test',
    });
    expect(calls[4]).toMatchObject({
      method: 'GET',
      url: '/api/dubbing/series-bible/tmdb%3Atv%3A123',
    });
    expect(calls[5]).toMatchObject({
      method: 'PUT',
      url: '/api/dubbing/series-bible/tmdb%3Atv%3A123',
      body: {
        scope_level: 'series',
        title: 'Sample Show',
        tone_style: 'warm family',
        style_genre: 'preschool_kids',
        honorific_hint: 'bố/mẹ - con',
        locked_by_user: true,
        force_overwrite_locked: false,
      },
    });
    expect(calls[6]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/series-bible/tmdb%3Atv%3A123/regenerate',
      body: {
        style_genre: 'preschool_kids',
        honorific_hint: 'bố/mẹ - con',
        force_overwrite_locked: false,
      },
    });
    expect(calls[7]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/jobs/job_99/remix',
      body: { mix_mode: 'broadcast_v5' },
    });
    expect(calls[8]).toMatchObject({
      method: 'POST',
      url: '/api/dubbing/wizard/infer-genre',
      body: {
        title: 'Sample Donghua',
        genres: ['Animation', 'Fantasy'],
        original_language: 'zh',
        origin_country: ['CN'],
        content_rating: 'TV-14',
        keywords: ['cultivation'],
      },
    });
  });

  it('filters embedding models out, enforces vision/systemone routing groups, and builds 3 presets', () => {
    const models = normalizeLlmModels([
      { id: 'text-embed-3', embedding: true },
      { id: 'gemini-2.5-pro', tier: 'standard', vision: true },
      { id: 'gemini-2.5-flash', tier: 'economy', vision: false },
      { id: 'sysone-check', systemone: true },
    ]);

    expect(models.map((m) => m.id)).toEqual(['gemini-2.5-pro', 'gemini-2.5-flash', 'sysone-check']);

    const vlmOpts = buildLlmTaskModelOptions('vlm_scene', models, 'Standard');
    expect(vlmOpts.map((o) => o.value)).toEqual(['Standard', 'gemini-2.5-pro', 'disabled']);
    expect(vlmOpts[0].sub).toContain('75s timeout');

    const sysOpts = buildLlmTaskModelOptions('systemone_verifier', models, 'disabled');
    expect(sysOpts.map((o) => o.value)).toEqual(['disabled', 'sysone-check']);

    const textOpts = buildLlmTaskModelOptions('translation_emotion', models, 'Standard');
    expect(textOpts.some((o) => o.value === 'text-embed-3')).toBe(false);

    const hybrid = buildLlmTaskPreset('studio_hybrid', models);
    expect(hybrid.vlm_scene).toBe('Standard');
    expect(hybrid.systemone_verifier).toBe('sysone-check');
    expect(hybrid.shorten_qc).toBe('gemini-2.5-flash');

    const allStd = buildLlmTaskPreset('all_standard', models);
    expect(Object.values(allStd).every((v) => v === 'Standard')).toBe(true);

    const eco = buildLlmTaskPreset('economy', models);
    expect(eco.vlm_scene).toBe('disabled');
    expect(eco.systemone_verifier).toBe('disabled');
    expect(eco.translation_emotion).toBe('gemini-2.5-flash');
  });

  it('sends strict v6.2.0 JSON bodies for retryDubbingJob, reconcileDubbingJobTts, and quick recovery actions', async () => {
    const calls: Array<{ url: string; method: string; body: unknown }> = [];
    const fetchMock = vi
      .fn()
      .mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
        calls.push({
          url: String(input),
          method: init?.method ?? 'GET',
          body: init?.body ? JSON.parse(String(init.body)) : undefined,
        });
        return new Response(JSON.stringify({ ok: true }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      });
    configureClient({ fetch: fetchMock });

    await retryDubbingJob('job_42', {
      from_step: 'synthesizing',
      enable_asr: false,
      reconcile_tts_holds: true,
    });
    await reconcileDubbingJobTts('job_42');
    await reconcileDubbingJobTts('job_42', { resume: false, clear_provider_hold: true });
    await runQuickRecoveryAction('job_42', 'retry_asr');
    await runQuickRecoveryAction('job_42', 'reconcile_tts');
    await runQuickRecoveryAction('job_42', 'retry_publish');

    expect(buildQuickRecoveryPayload('retry_asr')).toEqual({
      endpoint: 'retry',
      body: { from_step: 'transcribing', enable_asr: true },
    });
    expect(buildQuickRecoveryPayload('reconcile_tts')).toEqual({
      endpoint: 'reconcile-tts',
      body: { resume: true, clear_provider_hold: true },
    });
    expect(buildQuickRecoveryPayload('retry_publish')).toEqual({
      endpoint: 'retry',
      body: { from_step: 'publishing' },
    });

    expect(calls).toEqual([
      {
        method: 'POST',
        url: '/api/dubbing/jobs/job_42/retry',
        body: {
          from_step: 'synthesizing',
          enable_asr: false,
          reconcile_tts_holds: true,
        },
      },
      {
        method: 'POST',
        url: '/api/dubbing/jobs/job_42/reconcile-tts',
        body: { resume: true, clear_provider_hold: true },
      },
      {
        method: 'POST',
        url: '/api/dubbing/jobs/job_42/reconcile-tts',
        body: { resume: false, clear_provider_hold: true },
      },
      {
        method: 'POST',
        url: '/api/dubbing/jobs/job_42/retry',
        body: { from_step: 'transcribing', enable_asr: true },
      },
      {
        method: 'POST',
        url: '/api/dubbing/jobs/job_42/reconcile-tts',
        body: { resume: true, clear_provider_hold: true },
      },
      {
        method: 'POST',
        url: '/api/dubbing/jobs/job_42/retry',
        body: { from_step: 'publishing' },
      },
    ]);
  });
});
