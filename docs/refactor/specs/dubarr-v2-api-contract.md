# Flasharr V3 ↔ Dubarr V2 — API & JSON Contract Reference

Ngày: `2026-12-23` · Đi kèm: [flasharr-dubarr-v2-handoff.md](./dubarr-v2-handoff.md)

Tài liệu này được đối chiếu trực tiếp từ `media_dubbing/{models,api}.py` (Dubarr V2) và `crates/server/src/http/{routes,dto}/` (Flasharr V3). **Không chứa secret thật.**

---

## 1. Topology & Xác thực

```text
Browser ──(session cookie)──▶ Flasharr V3 (CT 112 :8686)
                                 │  ▲
     Authorization: Bearer       │  │  X-Api-Key: <FLASHARR_API_KEY>
       <DUBBING_API_KEY>         ▼  │
                              Dubarr V2 (VM200 :8787)
                                 │
                                 ▼  (chỉ khi publish/rollback được chọn rõ)
                              Publisher (LXC 110 :8788)
```

- **Flasharr → Dubarr:** gửi `Authorization: Bearer <DUBBING_API_KEY>` (hoặc `X-API-Key: <DUBBING_API_KEY>`). Mọi route `/api/v1/*` trừ `/api/v1/health` đều yêu cầu auth (`401` nếu thiếu/sai).
- **Dubarr → Flasharr:** gửi header `X-Api-Key: <FLASHARR_API_KEY>`. Không dùng API key trong query string.
- **Đường dẫn media:** chấp nhận `/data/media/{movies,tv}/...` hoặc `/mnt/media/{movies,tv}/...`, canonicalize bằng `Path.resolve().is_relative_to(...)`; path traversal hoặc thư mục ngoài root trả `400`.

---

## 2. Bảng Endpoint Dubarr V2 (`/api/v1/*`) — Đã có trong code

| Method | Path (Dubarr) | BFF Path đề xuất (Flasharr) | Mục đích & ghi chú |
|---|---|---|---|
| `GET` | `/api/v1/health` | `/api/dubbing/health` | Trạng thái service, GPU/VRAM, publisher, monthly stats (public trên Dubarr, yêu cầu session trên Flasharr) |
| `GET` | `/api/v1/library/browse?type=movies\|tv&path=` | *(không bắt buộc)* | Browse RO `/mnt/media/{movies,tv}` |
| `GET` | `/api/v1/voices` | `/api/dubbing/voices` | Query: `provider` (`vibi`\|`elevenlabs`\|`dry_run`), `q`, `language`, `page` (≥1), `page_size` (1–200), `refresh`, `dry_run`. Trả `{provider, elevenlabs_configured, total, page, page_size, voices[]}` |
| `POST` | `/api/v1/probe-status` | `/api/dubbing/probe-status` | Kiểm tra sidecar/managed track theo danh sách canonical paths |
| `GET` | `/api/v1/rosters/{scope_key}` | `/api/dubbing/rosters/:scope_key` | Lấy character roster đã lưu (`404` nếu chưa có) |
| `PUT` | `/api/v1/rosters/{scope_key}` | `/api/dubbing/rosters/:scope_key` | Chuẩn hóa & lưu roster từ `episode_credits` / `season_aggregate_credits` hoặc `roster` có sẵn |
| `GET` | `/api/v1/voice-mappings/{scope_key}` | `/api/dubbing/voice-mappings/:scope_key` | Lấy mapping revision mới nhất (`404` nếu chưa có) |
| `POST` | `/api/v1/voice-mappings/{scope_key}` | `/api/dubbing/voice-mappings/:scope_key` | Tạo mapping revision bất biến mới (`rev_...`) |
| `GET` | `/api/v1/voice-mappings/{scope_key}/resolve?season_key=&episode_key=` | `/api/dubbing/voice-mappings/:scope_key/resolve` | Resolve kế thừa `series → season → episode` |
| `POST` | `/api/v1/batches/plan` | `/api/dubbing/batches/plan` | Tạo batch/job Phase A; hỗ trợ `client_request_id` (`200` replay, `409` xung đột payload), pin `voice_mapping_revision` (`400` nếu revision không tồn tại) |
| `GET` | `/api/v1/batches?limit=50` | `/api/dubbing/batches` | Danh sách batch gần đây |
| `GET` | `/api/v1/batches/{batch_id}` | `/api/dubbing/batches/:batch_id` | Chi tiết batch + jobs + cues + speakers + estimates |
| `PUT` | `/api/v1/batches/{batch_id}/casting` | `/api/dubbing/batches/:batch_id/casting` | Cập nhật `speaker_id -> voice_id` (legacy/bổ sung) |
| `POST` | `/api/v1/batches/{batch_id}/approve` | `/api/dubbing/batches/:batch_id/approve` | Phê duyệt Phase B |
| `POST` | `/api/v1/batches/{batch_id}/cancel` | `/api/dubbing/batches/:batch_id/cancel` | Hủy batch đang chờ/chạy |
| `GET` | `/api/v1/jobs/{job_id}/cues` | `/api/dubbing/jobs/:job_id/cues` | Lấy `v2_cue_table` (đầy đủ evidence, `assignment_status`, `machine_assignment`, `user_override`) |
| `PATCH` | `/api/v1/jobs/{job_id}/cues` | `/api/dubbing/jobs/:job_id/cues` | Sửa nhân vật theo `cue_id` hoặc `speaker_cluster`, tăng `revision`, giữ nguyên `machine_assignment` |
| `GET` | `/api/v1/jobs/{job_id}/review-items` | `/api/dubbing/jobs/:job_id/review-items` | Chỉ trả các cue `unknown`/`ambiguous`/`overlap`/`multi_turn` kèm ngữ cảnh ±1 |
| `GET` | `/api/v1/jobs/{job_id}/speakers/{speaker_id}.mp3` | `/api/dubbing/jobs/:job_id/speakers/:speaker_id.mp3` | Audio clip gốc của cụm giọng để review ngoại lệ |
| `POST` | `/api/v1/jobs/{job_id}/preview` | `/api/dubbing/jobs/:job_id/preview` | Tạo clip preview đa giọng ngắn (trả path + credits; *cần thêm route stream audio phía Dubarr*) |
| `GET` | `/api/v1/jobs/{job_id}/export.vtt?use_translated=true` | `/api/dubbing/jobs/:job_id/export.vtt` | Xuất WebVTT (`text/vtt`) từ `v2_cue_table` |
| `GET` | `/api/v1/jobs/{job_id}/export.srt?use_translated=true` | `/api/dubbing/jobs/:job_id/export.srt` | Xuất SDH SRT từ `v2_cue_table` |
| `GET` | `/api/v1/events` | WS topic `dubbing` | SSE stream tiến độ realtime |
| `DELETE` | `/api/v1/artifacts` | `/api/dubbing/artifacts` | Rollback track/sidecar qua Publisher & xóa scratch dir |
| `GET`/`PUT` | `/api/v1/glossaries/{scope_key}` | `/api/dubbing/glossaries/:scope_key` | Glossary tên nhân vật / xưng hô theo series |
| `GET`/`PUT` | `/api/v1/casting-profiles/{scope_key}` | `/api/dubbing/casting-profiles/:scope_key` | Profile gán giọng legacy theo `speaker_id` |

### Endpoint đề xuất bổ sung phía Dubarr (chưa có)
- `GET /api/v1/jobs/{job_id}/preview.mp3` (stream audio preview)
- `GET /api/v1/jobs/{job_id}/output` (stream/download `.mkv`/`.mp4` mới đã mux)
- Mở rộng `BatchOptions.mix_mode` từ `Literal["demucs", "ducking"]` thành `Literal["demucs", "ducking", "voice_only"]`.

---

## 3. Bảng Endpoint Flasharr V3 (gọi ngược từ Dubarr)

| Method | Path | Trạng thái | Ghi chú |
|---|---|---|---|
| `GET` | `/api/library/series/:id` | Live | Lấy thông tin series & files |
| `GET` | `/api/library/movies/:id` | Live | Lấy thông tin movie & files |
| `GET` | `/api/subtitles/file/:file_id` | Live | Liệt kê probe tracks & stored subtitles |
| `POST` | `/api/subtitles/search` | Live | Tìm ứng viên VI/EN; **`503` = provider timeout** (Dubarr map thành `FlasharrProviderTimeoutError`, không coi là `[]`) |
| `POST` | `/api/subtitles/download` | Live | Tải ứng viên subtitle được chọn |
| `GET` | `/api/discovery/movie/:id/credits` | Source tree (chưa rebuild) | Trả `MediaCreditsDto` (`source: "TMDB"`) |
| `GET` | `/api/discovery/series/:id/season/:season/credits` | Source tree (chưa rebuild) | Trả `season_aggregate_cast[]` |
| `GET` | `/api/discovery/series/:id/season/:season/episode/:episode/credits` | Source tree (chưa rebuild) | Trả `cast[]`, `guest_stars[]` và best-effort `season_aggregate_cast[]` |

---

## 4. Payload JSON mẫu (đối chiếu đúng schema)

### 4.1. `PUT /api/v1/rosters/tmdb:tv:12225:s03`
```json
{
  "source_ids": {
    "tmdb_series_id": 12225,
    "tmdb_episode_id": 475852,
    "library_series_id": 58,
    "library_file_id": 1789
  },
  "episode_credits": {
    "cast": [
      {
        "person_id": 1001,
        "name": "Morwenna Banks",
        "character": "Mummy Pig / Madame Gazelle"
      },
      {
        "person_id": 1002,
        "name": "Oliver May",
        "character": "George Pig"
      }
    ],
    "guest_stars": [
      {
        "person_id": 1003,
        "name": "Alice May",
        "character": "George Pig"
      }
    ]
  },
  "season_aggregate_credits": {
    "season_aggregate_cast": []
  }
}
```
Kết quả chuẩn hóa:
- `Mummy Pig` và `Madame Gazelle` có 2 `character_id` khác nhau (`split_from_raw_role: true`).
- `George Pig` gộp chung 1 `character_id` với `person_ids: [1002, 1003]`.
- Tất cả entries đều có `appearance_verified: false`.

### 4.2. `POST /api/v1/voice-mappings/tmdb:tv:12225`
```json
{
  "scope_level": "series",
  "mappings": {
    "chr_example_peppa": {
      "provider": "vibi",
      "voice_id": "FGY2WhTYpPnrIDTdsKH5",
      "model_id": "eleven_flash_v2_5",
      "language_code": "vi"
    }
  },
  "unknown_fallback": {
    "mode": "fallback_voice",
    "provider": "vibi",
    "voice_id": "hpp4J3VqNfWAUOO0d1Us"
  }
}
```
Response trả về `revision` bất biến (ví dụ `"rev_7f5bb14c6f58"`).

### 4.3. `POST /api/v1/batches/plan` (Full V2 Payload)
```json
{
  "scope": "episode",
  "scope_ref": "tv:58:s03e01",
  "title": "Peppa Pig — S03E01 Work and Play",
  "client_request_id": "flasharr_ep1789_rev_7f5bb14c6f58_01",
  "items": [
    {
      "file_id": "1789",
      "path": "/data/media/tv/Peppa Pig/Season 3/Peppa Pig S03E01 Work and Play (1080p Web x265 10bit Tigole).mkv",
      "label": "S03E01",
      "media_type": "episode",
      "library_series_id": 58,
      "library_file_id": 1789,
      "tmdb_id": 475852,
      "tvdb_id": 346739,
      "season_number": 3,
      "episode_number": 1,
      "source_audio_track_id": 1,
      "source_subtitle_track_id": null
    }
  ],
  "options": {
    "voice_mode": "multi_voice",
    "mix_mode": "demucs",
    "publish_mode": "auto",
    "model": "eleven_flash_v2_5",
    "enable_asr": true,
    "target_language": "vi",
    "voice_mapping_revision": "rev_7f5bb14c6f58",
    "review_mode": "exceptions_only",
    "unknown_fallback_policy": {
      "mode": "fallback_voice",
      "voice_id": "hpp4J3VqNfWAUOO0d1Us"
    },
    "output_policy": {
      "mode": "new_file",
      "keep_background": true,
      "embed_subtitles": true,
      "auto_publish": false
    }
  }
}
```
Mã lỗi chuẩn:
- `400`: path thoát media root, ID ≤ 0, track ID < 0, hoặc `voice_mapping_revision` không tồn tại.
- `401`: thiếu/sai API key.
- `409`: `client_request_id` đã tồn tại nhưng body khác digest.

### 4.4. `PATCH /api/v1/jobs/{job_id}/cues`
```json
{
  "cue_id": 12,
  "speaker_cluster": null,
  "character_id": "chr_example_peppa",
  "character_name": "Peppa Pig",
  "verified_by": "user"
}
```
*(Gửi `speaker_cluster: "SPEAKER_00"` và `cue_id: null` để sửa cả cụm giọng.)*

### 4.5. `POST /api/v1/jobs/{job_id}/preview`
```json
{
  "cue_ids": [1, 2, 10],
  "max_cues": 6,
  "dry_run": false
}
```
Response:
```json
{
  "job_id": "job_...",
  "preview_path": "/mnt/ssd/.../preview/preview.mp3",
  "cue_ids": [1, 2, 10],
  "credits": 24.5,
  "usd": 0.0,
  "cache_hits": 1,
  "dry_run": false,
  "warnings": []
}
```

### 4.6. `timing_report` & `qc_report` (trong `job.artifacts`)
```json
{
  "job_id": "job_...",
  "total_cues": 85,
  "unknown_count": 4,
  "ambiguous_count": 0,
  "overlap_count": 0,
  "mix_mode": "demucs",
  "timing": {
    "total_cues": 85,
    "covered_cues": 85,
    "missing_count": 0,
    "missing_cue_ids": [],
    "overrun_count": 3,
    "overlap_count": 0,
    "start_deviation_ms": { "p50": 0, "p95": 0, "max": 0 },
    "end_deviation_ms": { "p50": 120, "p95": 480, "max": 910 }
  },
  "credits": { "chars": 1695, "credits": 860.0, "usd": 0.0 },
  "source_unchanged": true,
  "warnings": [
    "4 cue(s) remain UNKNOWN (fallback voice does not verify identity)",
    "Demucs source-minus-vocals residual bed is not a guaranteed clean M&E stem; inspect for leakage"
  ]
}
```

### 4.7. SSE Events (`GET /api/v1/events`) → WebSocket topic `dubbing`
```json
{
  "seq": 42,
  "type": "job.mixing",
  "ts": 1798014000.12,
  "data": {
    "batch_id": "batch_...",
    "job_id": "job_...",
    "status": "mixing",
    "progress": 0.91,
    "label": "S03E01",
    "message": "Mixing final audio (demucs)",
    "estimate": {},
    "actual_cost_usd": 0.0,
    "error": null
  }
}
```
Danh sách event types: `job.queued`, `job.preparing`, `job.demucs`, `job.transcribing`, `job.diarizing`, `job.translating`, `job.awaiting_approval`, `job.needs_auto_recheck`, `job.needs_gpu`, `job.needs_tts_reconciliation`, `job.synthesizing`, `job.mixing`, `job.publishing`, `job.published`, `job.completed`, `job.failed`, `job.skipped`, `job.cancelled`, `batch.updated`.
