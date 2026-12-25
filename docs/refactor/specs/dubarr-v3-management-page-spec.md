# Dubarr V3.0.4 → Flasharr: Đặc tả & Checklist Xây dựng Trang Quản lý Dubarr (`/dubbing`)

**Mục tiêu:** Xây dựng trang **Dubarr Management** ngay trong Flasharr (tổ chức bảng phân cấp giống **Downloads Table + Download Item**), cho phép theo dõi telemetry, cấu hình live BYOK TTS / Whisper ASR / GPU, điều khiển lẻ từng `job_id` (Detail, Approve, Cancel thực sự, Retry, Retry with Whisper ASR, Delete), duyệt lỗi **Exception-First Cue Review**, nghe A/B WAV và **Surgical Re-synth**.

**Nguyên tắc bất biến:**
- Browser **chỉ gọi Flasharr BFF (`/api/dubbing/*`)** phía sau `require_session`. Không gọi thẳng Dubarr và **không bao giờ để lộ `DUBBING_API_KEY`** hay các BYOK API key ra frontend.
- `GET /api/v1/settings` của Dubarr chỉ trả về cờ boolean (`*_configured`), không trả raw secret. Khi `PUT /api/v1/settings`, field key rỗng nghĩa là **giữ nguyên key hiện tại**; muốn xóa key phải gửi `"clear_<key_name>": true`.

---

## Phần 1 — Checklist việc cần làm

### 1.1. Flasharr Backend BFF (Rust / Axum)
Các file liên quan:
- `backend/crates/server/src/http/routes/mod.rs` (đăng ký route cùng nhóm `/api/dubbing/*` ở lines 506–645)
- `backend/crates/server/src/http/routes/dubbing.rs` & `dubbing_tests.rs`
- `backend/crates/server/src/http/dto/dubbing.rs`
- `backend/crates/server/src/bootstrap/dubbing_relay.rs`

**Danh sách BFF routes cần bổ sung (proxy sang `DUBBING_URL/api/v1/*` với header `Authorization: Bearer <DUBBING_API_KEY>`):**

| # | Flasharr BFF Route | Upstream Dubarr Endpoint | Response Type | Ghi chú |
|---|---|---|---|---|
| 1 | `GET /api/dubbing/capabilities` | `GET /api/v1/capabilities` | `json_response` | Discovery version, providers, feature flags |
| 2 | `GET /api/dubbing/runtime-settings` | `GET /api/v1/settings` | `json_response` | Đọc cấu hình BYOK TTS, Whisper ASR, GPU |
| 3 | `PUT /api/dubbing/runtime-settings` | `PUT /api/v1/settings` | `json_response` | Lưu live vào SQLite Dubarr (không cần restart) |
| 4 | `GET /api/dubbing/jobs` | `GET /api/v1/jobs?status=&batch_id=&limit=` | `json_response` | List phẳng các job (hỗ trợ filter query) |
| 5 | `POST /api/dubbing/jobs/plan` | `POST /api/v1/jobs/plan` | `json_response` | Tạo 1 standalone job |
| 6 | `GET /api/dubbing/jobs/{job_id}` | `GET /api/v1/jobs/{job_id}` | `json_response` | Enriched job detail cho **Job Inspector Modal** |
| 7 | `PUT /api/dubbing/jobs/{job_id}/casting` | `PUT /api/v1/jobs/{job_id}/casting` | `json_response` | Sửa voice casting riêng 1 job |
| 8 | `POST /api/dubbing/jobs/{job_id}/approve` | `POST /api/v1/jobs/{job_id}/approve` | `json_response` | Approve lẻ 1 job (`awaiting_approval` → `approved`) |
| 9 | `POST /api/dubbing/jobs/{job_id}/cancel` | `POST /api/v1/jobs/{job_id}/cancel` | `json_response` | **True cancel** lẻ 1 job |
| 10 | `POST /api/dubbing/jobs/{job_id}/retry` | `POST /api/v1/jobs/{job_id}/retry?phase=&enable_asr=` | `json_response` | Retry job; hỗ trợ query `enable_asr=true` |
| 11 | `DELETE /api/dubbing/jobs/{job_id}` | `DELETE /api/v1/jobs/{job_id}` | `json_response` | Xóa job đã dừng (`409` nếu đang chạy) |
| 12 | `DELETE /api/dubbing/batches/{batch_id}` | `DELETE /api/v1/batches/{batch_id}` | `json_response` | Xóa batch đã dừng (`409` nếu có job active) |
| 13 | `GET /api/dubbing/jobs/{job_id}/cues/{cue_id}/original.wav` | `GET /api/v1/jobs/{job_id}/cues/{cue_id}/original.wav` | `binary_response` (`audio/wav`) | Nghe đối chiếu audio gốc của cue |
| 14 | `GET /api/dubbing/jobs/{job_id}/cues/{cue_id}/dub.wav` | `GET /api/v1/jobs/{job_id}/cues/{cue_id}/dub.wav` | `binary_response` (`audio/wav`) | Nghe audio đã dub của cue |
| 15 | `POST /api/dubbing/jobs/{job_id}/cues/{cue_id}/resynth` | `POST /api/v1/jobs/{job_id}/cues/{cue_id}/resynth` | `json_response` | Re-synth đúng 1 cue (cue khác hit cache) |

**Kiểm tra thêm ở Backend:**
- Dùng `validate_segment` cho `job_id`, `batch_id`, `cue_id` trước khi ghép URL upstream.
- Trong `dubbing_relay.rs`: đảm bảo relay đủ các event SSE từ Dubarr: `job.queued`, `job.updated`, `job.deleted`, `batch.updated`, `batch.deleted`, `settings.updated` vào `Topic::Dubbing`.
- Khi Flasharr gọi `POST /api/v1/batches/plan` từ luồng tạo job:
  - Không hardcode `enable_asr: false` nếu muốn kế thừa cấu hình `default_enable_asr` trên Dubarr (hoặc chỉ gửi `enable_asr_explicit: true` khi người dùng chủ động bật/tắt trên UI).
  - Nên để `whisper_model` kế thừa `default_whisper_model` trừ khi user chọn tay (`whisper_model_explicit: true`).

---

### 1.2. Flasharr Frontend API & Store (Svelte / TypeScript)
Các file liên quan:
- `frontend/src/lib/api/dubbing.ts`
- `frontend/src/lib/stores/dubbing.svelte.ts`
- `frontend/src/lib/api/dubbing.test.ts` & `frontend/src/lib/stores/dubbing.test.ts`

**Checklist:**
1. Thêm TypeScript types & API functions cho toàn bộ 15 BFF endpoints ở mục 1.1 (`getCapabilities`, `getRuntimeSettings`, `putRuntimeSettings`, `listJobs`, `planSingleJob`, `getJobDetail`, `updateJobCasting`, `approveJob`, `cancelJob`, `retryJob`, `deleteJob`, `deleteBatch`, `resynthCue`, helper URL `cueOriginalAudioUrl(jobId, cueId)`, `cueDubAudioUrl(jobId, cueId)`).
2. Sửa/kiểm tra `patchJobCues` & `resynthCue` đúng schema Pydantic của Dubarr (xem mục 2.4).
3. Trong `dubbing.svelte.ts`:
   - State cho `health`, `batches`, `filter` (`all | active | awaiting | done | stopped`), `search`, `expandedBatches` (`Set<string>`), `selectedDetailJobId`, `reviewJobId`.
   - Lắng nghe WebSocket `Topic::Dubbing` → debounce ~250ms gọi `refreshBatches()` + `refreshHealth()`, và tự động refresh `getJobDetail(selectedDetailJobId)` nếu Job Inspector Modal đang mở.

---

### 1.3. Trang UI `/dubbing` (`frontend/src/routes/dubbing/+page.svelte` + components)
Tuân thủ `docs/DESIGN_LANGUAGE.md` của Flasharr và cấu trúc tương đồng trang `/downloads`:

1. **Header Bar**:
   - Title + trạng thái kết nối Dubarr (`Live` / `Reconnecting` / `Offline`).
   - Nút **Dubarr Settings** (mở Runtime Settings Modal).
   - Nút **Refresh**.
2. **4-Card Telemetry Strip** (từ `GET /api/dubbing/health`):
   - **Compute / GPU**: `gpu.memory_free_mb` MiB free (`gpu.name · used/total MiB`) + `compute.device`.
   - **TTS Provider (BYOK)**: `tts_provider_label` + badge `Configured / Needs API Key` + `default_model` (click card mở Runtime Settings Modal).
   - **Worker Lanes**: `lanes.gpu_lane.active_job_id` & `lanes.io_lane.active_job_id`.
   - **Monthly Usage**: `budget.credits` + trạng thái `publisher` & `jellyfin_reachable`.
3. **Unified Queue Table (Downloads-style Hierarchy)**:
   - Toolbar: Search (`title`, `label`, `job_id`, `source_path`), Filter tabs (`All`, `Running`, `Awaiting`, `Done`, `Failed / Cancelled`), nút `Expand All / Collapse All`.
   - Bảng phân cấp:
     - `batch.jobs.length === 1`: render thẳng **1 leaf job row** (click row → mở Job Inspector Modal).
     - `batch.jobs.length > 1`: render **1 batch header row** (chevron expand/collapse, aggregate status/progress/credits, nút `Cancel Batch`, `Delete`) + các **child job rows** bên dưới với thao tác lẻ từng job (`Detail`, `Approve`, `Cancel`, `Retry`, `Delete`).
   - Cột: `Job / Media` · `Source` (`flasharr` / `manual`) · `Status` · `Stage & Progress` (thanh indeterminate khi `queued`/`probing`/`preparing`, determinate `%` khi đang chạy) · `Credits` · `Actions`.
4. **3 Modals bắt buộc**:
   - **Job Inspector Modal** (`GET /api/dubbing/jobs/{job_id}`):
     - 9-step Pipeline Stepper (`Queued` → `Demucs` → `Whisper` → `ECAPA` → `Translate` → `Approval` → `TTS` → `Mix & QC` → `Done`).
     - Live progress banner + 8 stat tiles (`Cues / UNKNOWN`, `Credits`, `Duration`, `Audio Track`, `Vocal Policy`, `Speaker Matcher`, `Timing p50`, `Input Source`).
     - Khối `error` (nếu fail) + `qc_report.warnings` + `source_path` / `output_video` / `output_mka`.
     - Footer actions: `Review Cues & A/B Audio`, `Approve`, `Cancel Job`, `Retry`, **`Retry with Whisper ASR`** (hiện nổi bật khi `status === "failed"` và `error` có `enable_asr` hoặc `no text subtitles`), `Delete`.
   - **Exception-First Cue Review Modal**:
     - Tab filter `Exceptions / UNKNOWN` (mặc định) vs `All Cues`.
     - Sticky A/B Audio player bar (phát `/original.wav` và `/dub.wav` qua BFF).
     - Danh sách cue card: sửa inline `character_name` + `translated_text` + nút **Save & Re-synth**.
   - **Dubarr Runtime Settings Modal** (`GET/PUT /api/dubbing/runtime-settings`):
     - `tts_provider` (`9router` | `vibi_direct` | `elevenlabs` | `dry_run`), `elevenlabs_default_model` (`eleven_v3` | `eleven_flash_v2_5`).
     - URL + password input (để trống = giữ key cũ) cho 9Router, Vibi Direct, ElevenLabs + nút clear key nếu cần.
     - `compute_device` (`cuda` | `auto` | `cpu`) + switch `allow_cpu_fallback`.
     - `default_whisper_model` (`large-v3-turbo` | `large-v3` | `medium` | `small`) + switch **`default_enable_asr` (Whisper ASR Fallback)**.

---

## Phần 2 — API Contracts & Schemas chuẩn xác từ Dubarr

### 2.1. Status Grouping & Valid Actions
- **Running (`active`)**: `queued`, `probing`, `preparing`, `demucs`, `transcribing`, `diarizing`, `translating`, `approved`, `synthesizing`, `mixing`, `qc`, `publishing`
  - Cho `Cancel`; chỉ cho `Delete` khi `queued` hoặc `approved` (job đang chạy thật sẽ trả `409`).
- **Awaiting (`awaiting`)**: `awaiting_approval`, `needs_auto_recheck`, `needs_tts_reconciliation`
  - Cho `Approve` khi `awaiting_approval`, `Review Cues`, `Cancel`, `Delete`.
- **Done (`done`)**: `completed`, `published`
  - Cho `Detail`, `Review Cues`, `Delete`.
- **Failed / Cancelled (`stopped`)**: `failed`, `cancelled`, `skipped`
  - Cho `Retry`, `Retry with Whisper ASR` (`?enable_asr=true`), `Delete`.

### 2.2. `GET /api/v1/settings` & `PUT /api/v1/settings`
```json
{
  "tts_provider": "9router",
  "tts_provider_label": "9Router (Vibi Proxy)",
  "tts_configured": true,
  "elevenlabs_default_model": "eleven_v3",
  "nine_router_url": "http://127.0.0.1:20128/v1",
  "nine_router_model": "Cheap",
  "nine_router_api_key_configured": true,
  "vibi_api_url": "https://api.vibi.ai/v1",
  "vibi_api_key_configured": false,
  "vibi_spending_mode": "uncapped",
  "vibi_language_code": "vi",
  "elevenlabs_api_key_configured": false,
  "compute_device": "cuda",
  "allow_cpu_fallback": false,
  "default_enable_asr": true,
  "default_whisper_model": "large-v3"
}
```

### 2.3. `GET /api/v1/jobs/{job_id}` (Enriched Detail)
Trả về các trường job chuẩn cộng thêm:
- `batch_status`, `batch_title`, `scope`, `scope_ref`, `options`, `input_source` (`"flasharr"` | `"manual"`)
- `cue_count`, `unknown_count`, `speaker_count`
- `stage_summary`: `{ source_audio_stream_index, vocal_policy, character_matcher, emotion_director, timing_report, qc_report, output_mka, output_video, review_item_count }`

### 2.4. Cue Patch & Surgical Re-synth (Đúng Pydantic Schema)
- **`PATCH /api/v1/jobs/{job_id}/cues`** (`CuePatchRequest`):
  ```json
  {
    "cue_id": 12,
    "character_name": "Bandit",
    "translated_text": "Đi nào các con!",
    "verified_by": "user"
  }
  ```
- **`POST /api/v1/jobs/{job_id}/cues/{cue_id}/resynth`** (`CueResynthRequest`):
  ```json
  {
    "character_name": "Bandit",
    "voice_id": null,
    "text": "Đi nào các con!",
    "dry_run": null,
    "remix_and_publish": false
  }
  ```

### 2.5. Error Codes cần xử lý trên UI
- `401`: Thiếu/sai `DUBBING_API_KEY` trong Flasharr Settings.
- `402`: Vượt budget cap (`BudgetCapExceededError`).
- `409`: Job đang active (không cho delete/retry), sai trạng thái approve, hoặc `needs_tts_reconciliation`.
- `422`: Validation lỗi enum/payload.
- `424` (từ Flasharr BFF): Dubarr upstream `502`/`504` hoặc offline.

---

## Phần 3 — Test & Verification Plan cho Flasharr
1. **Rust unit/route tests** (`dubbing_tests.rs`): test toàn bộ 15 BFF routes mới (auth `require_session`, `validate_segment` chặn `..` / `/`, status pass-through `409`/`422`/`424`, binary WAV passthrough cho `original.wav` & `dub.wav`).
2. **Frontend Vitest** (`dubbing.test.ts`, `dubbingReviewHelpers.test.ts`): test store grouping batch/single job, SSE event debounce, Cue Patch/Resynth payload format.
3. **Build check**:
   - `cargo test` trong `flasharr/backend`
   - `npm run check` & `npm test` trong `flasharr/frontend`
4. **Live smoke test**: mở `/dubbing` trên Flasharr, bật/tắt `default_enable_asr` trong Runtime Settings, cancel & retry 1 job đang chạy/failed, mở Cue Review nghe A/B WAV.
