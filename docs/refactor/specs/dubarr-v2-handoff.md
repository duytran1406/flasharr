# Bàn giao tích hợp Flasharr V3 → Dubarr V2 (Full Luồng)

Ngày: `2026-12-23` · Tài liệu tham chiếu đi kèm: [flasharr-dubarr-v2-api-contract.md](./dubarr-v2-api-contract.md)

> [!IMPORTANT]
> **Mục tiêu:** Gửi trực tiếp cho team/project **Flasharr V3** để implement phần kết nối BFF, Settings/SecretStore, WebSocket relay và UI luồng End User đấu nối vào **Dubarr V2** (`media-dubbing`). **Không chứa API key hay secret thật** — dùng placeholder `<DUBBING_API_KEY>`, `<FLASHARR_API_KEY>`.

---

## 1. Hiện trạng 2 phía (Ground Truth — 2026-12-23)

| Hệ thống | Vị trí & Runtime | Trạng thái mã nguồn & triển khai |
|---|---|---|
| **Dubarr V2 (`media-dubbing`)** | VM200 `192.168.1.200:8787` (Python/FastAPI) | Đã implement đủ 6 mốc A–F, **148/148 pytest PASS**. Có `v2_casting.py`, `v2_cue_table.py`, `flasharr_client.py`, `pipeline/mux.py`, `pipeline/align.py`, `pipeline/subtitles.py` (trích speaker/SDH trước khi clean), Vibi qua 9Router uncapped, per-cue resume, và các route V2 `/rosters`, `/voice-mappings`, `/jobs/{id}/{cues,review-items,export.vtt,export.srt,preview}`. **Lưu ý:** service live trên VM200 **chưa restart** để nạp bản V2. |
| **Flasharr V3 — đã có live** | CT 112 `192.168.1.112:8686` (`flasharr-v3:3.0.0`, Rust/Axum + Svelte) | Live có Library APIs (`/api/library/{movies,series}/:id`), Subtitle APIs (`/api/subtitles/{file/:file_id,search,download,auto/:file_id}`), Discovery APIs, Auth (`X-Api-Key` / session / proxy auth). `Subdl` healthy (`543 ms`). |
| **Flasharr V3 — đã sửa trong source tree (chưa commit / chưa rebuild CT 112)** | `/mnt/ssd/agent-workspace/flasharr` | Đã bổ sung **10 file** (`+563/-14`) thêm 3 endpoint credits vào nhánh `discovery`: `GET /api/discovery/movie/:id/credits`, `GET /api/discovery/series/:id/season/:season/credits`, `GET /api/discovery/series/:id/season/:season/episode/:episode/credits`. Đã pass `tmdb_contract` (**8/8**) và `flasharr-server routes::` (**65/65**). |
| **Flasharr V3 — chưa có (phạm vi bàn giao này)** | Backend Rust + Frontend Svelte | Settings/SecretStore cho Dubarr, capability `"dubbing"`, Dubarr BFF proxy `/api/dubbing/*`, 5-scope DB expansion, SSE → WebSocket relay (`Topic::Dubbing`), và UI luồng 6 bước V2. |

---

## 2. Phân nhiệm & Nguyên tắc bất biến

### Phân nhiệm
- **Flasharr V3 owns:** chọn movie/episode/season/series/collection; cung cấp library/file/track IDs; lấy casting credits qua nhánh `discovery` hiện có (không để Dubarr tự xây TMDB client thứ 2); quản lý subtitle inspection/search/download; lưu `DUBBING_URL` và `DUBBING_API_KEY` phía server; BFF proxy `/api/dubbing/*`; WS relay; và giao diện người dùng cuối.
- **Dubarr V2 owns:** voice catalog chuẩn hóa (`GET /api/v1/voices`); character registry & revisioned voice mapping (kế thừa series → season → episode); phân cụm & phân vai từng cue (giữ bằng chứng và trạng thái `UNKNOWN`); per-cue Vibi TTS + durable ledger/cache/resume; căn timeline không trôi tích lũy; QC report; mux file mới; và publish qua Publisher LXC 110 (`:8788`) **chỉ khi được chọn rõ**.

### Bất biến kiến trúc & bảo mật (bắt buộc)
1. **Tách bạch định danh:** tuyệt đối không trộn `library_series_id`/`library_movie_id`, `library_file_id`, `tmdb_id`, `tvdb_id`, `season_number`, `episode_number`. Tên file chỉ để hiển thị.
2. **Không giả nhận diện:** credits/casting luôn có `appearance_verified: false`. Giọng fallback cho `UNKNOWN` **không bao giờ** biến `UNKNOWN` thành vai đã xác minh trong UI hay QC report.
3. **Không tự ghi đè file nguồn / không tự publish Jellyfin:** mặc định `output_policy.mode = "new_file"`, `auto_publish = false`. Chỉ gọi publish/remux hoặc đổi track mặc định khi người dùng xác nhận rõ.
4. **Chi phí & chống trùng:** không tự đặt hard spending cap trái yêu cầu PO. Hiển thị **`credits` thực tế** (không bịa tỷ giá USD cho Vibi). Mọi request `POST /api/v1/batches/plan` gửi kèm `client_request_id` để đảm bảo idempotency; không tự động nạp credit.
5. **Subtitle timeout ≠ không có subtitle:** khi Flasharr subtitle search trả `503`/timeout (ví dụ Podnapisi timeout), UI phải báo lỗi khả dụng provider rõ ràng và cho người dùng chọn *Thử lại* hoặc *Bật Whisper ASR*.
6. **Bảo mật API key:** lưu `DUBBING_API_KEY` trong `SqliteSecretStore` phía server. **Không bao giờ** trả API key xuống browser, không ghi vào log, không truyền qua query string `?token=`. Mọi route `/api/dubbing/*` mới phải nằm sau `require_session` (**không** thêm vào `PUBLIC_ROUTES`).

---

## 3. Lộ trình triển khai phía Flasharr V3 (F0 → F4)

```mermaid
flowchart LR
    F0["F0: Chốt 3 route Credits\n& regen TS DTO"] --> F1["F1: Settings, SecretStore\n& capability dubbing"]
    F1 --> F2["F2: Dubarr BFF Client\n5-scope & /api/dubbing/*"]
    F2 --> F3["F3: SSE → WS Relay\nTopic::Dubbing"]
    F2 --> F4["F4: Svelte UI\nLuồng 6 bước V2"]
    F3 --> F4
```

### F0 — Chốt & phát hành nhánh Discovery Credits đã có
- Rà soát 10 file credits đã sửa trong `/mnt/ssd/agent-workspace/flasharr/backend/crates/`:
  - `core/src/ports/{metadata,mod}.rs`
  - `core/src/app/discovery/service.rs`
  - `providers/src/tmdb/{models,client,mapper,provider}.rs`
  - `server/src/http/dto/discovery.rs`
  - `server/src/http/routes/{discovery,mod}.rs`
- Chạy `scripts/generate-api-types.sh` để xuất TS types: `CreditRoleDto`, `CreditEntryDto`, `MediaCreditsDto`.
- Xác nhận không làm ảnh hưởng các file dirty khác trong repo (không `git reset`/`clean`).

### F1 — Settings, SecretStore & Capability `"dubbing"`
- **Backend settings:** thêm section `dubbing` dưới `backend/crates/core/src/app/settings/` gồm:
  - `enabled: bool`
  - `url: String` (mặc định `http://192.168.1.200:8787`)
  - `default_model: String` (mặc định `eleven_flash_v2_5`)
  - `default_target_language: String` (mặc định `vi`)
  - `default_mix_mode: String` (mặc định `demucs`)
  - `default_output_mode: String` (mặc định `new_file`)
  - API key lưu qua `SqliteSecretStore` (masked khi đọc, tuân thủ test `the_api_key_is_never_returned_by_a_read`).
- **Capability:** tại `backend/crates/server/src/bootstrap/wiring.rs` (`capabilities()`) và `routes/capabilities.rs`, trả thêm `"dubbing"` khi `dubbing.enabled == true`, có `url` + API key (khuyến nghị kiểm tra `GET {url}/api/v1/health` có timeout ngắn + cache ngắn).
- **Frontend feature gate:** cập nhật `frontend/src/lib/features.ts` để nhận diện feature `"dubbing"`.

### F2 — Dubarr BFF Client, 5-Scope Expansion & Proxy Routes
- Tạo module mới:
  - `backend/crates/core/src/app/dubbing/` (client trait + service + 5-scope expansion)
  - `backend/crates/server/src/http/dto/dubbing.rs`
  - `backend/crates/server/src/http/routes/dubbing.rs`
  - Đăng ký vào `routes/mod.rs` (bắt buộc sau `require_session`).
- **5-Scope DB expansion** (đọc từ `EmbeddedCatalogStore`):

  | `scope` | `scope_ref` ví dụ | Quy tắc mở rộng `items[]` |
  |---|---|---|
  | `movie` | `movie:123` | 1 file từ bảng movies (`library_movie_id`, `library_file_id`, `tmdb_id`, canonical path) |
  | `episode` | `ep:1789` | 1 file episode (`library_series_id`, `library_file_id`, `tmdb_id`, `tvdb_id`, `season_number`, `episode_number`) |
  | `season` | `tv:58:s03` | Tất cả episode file của season theo thứ tự `episode_number` |
  | `series` | `tv:58` | Tất cả episode file theo `(season_number, episode_number)` |
  | `collection` | `col:9` | Tất cả movie/episode file thuộc collection |

- **Đồng bộ Roster sang Dubarr:** khi mở màn chọn giọng cho 1 title/episode, Flasharr gọi `DiscoveryService::{movie_credits, season_credits, episode_credits}` nội bộ rồi `PUT /api/v1/rosters/{scope_key}` sang Dubarr để chuẩn hóa (tách vai ghép thận trọng, gộp nhiều diễn viên cùng nhân vật, giữ `appearance_verified: false`).
- **Proxy routes `/api/dubbing/*`:** forward sang Dubarr `/api/v1/*` kèm `Authorization: Bearer <DUBBING_API_KEY>`, bao gồm streaming audio `GET /api/dubbing/jobs/:id/speakers/:speaker_id.mp3` (proxy bytes qua session auth của Flasharr, **không** đưa key vào URL browser). Chi tiết map route xem ở tài liệu contract đi kèm.

### F3 — Realtime SSE → WebSocket Relay
- Thêm `Topic::Dubbing` trong `backend/crates/core/src/domain/event.rs` và xử lý subscribe/replay trong `backend/crates/server/src/http/ws/feed.rs`.
- Chạy background task kết nối `GET {DUBBING_URL}/api/v1/events` (header `Authorization: Bearer <DUBBING_API_KEY>`, exponential backoff reconnect), parse SSE `event`/`data` và publish vào WS bus cho các sự kiện `job.*` và `batch.updated`.

### F4 — Frontend Svelte End-User Flow (6 bước V2)
1. **Settings Dubarr:** nhập URL, API key (masked), chọn default model/mix/output, nút *Test Connection* gọi `GET /api/dubbing/health` (hiển thị GPU/VRAM/status).
2. **Entry point & badge:** trên Movie / Series / Season / Episode / Collection pages hiển thị badge trạng thái từ `POST /api/dubbing/probe-status` và nút *Dub Tiếng Việt*.
3. **Bước 1–2 (Scope & Subtitle):** chọn audio/subtitle track nguồn, chế độ nền, chính sách `new_file`/`auto_publish`. Kiểm tra `GET /api/subtitles/file/:file_id` và `POST /api/subtitles/search` — nếu timeout `503` thì hiện lỗi provider timeout rõ ràng; nếu không có phụ đề phù hợp thì cho chọn chờ provider hoặc bật `enable_asr: true`.
4. **Bước 3 (Roster & Voice Mapping):** hiển thị danh sách nhân vật từ roster (ghi rõ `appearance_verified: false`), tìm kiếm/phân trang giọng từ `GET /api/dubbing/voices?provider=vibi`, chọn giọng theo **nhân vật**, chọn fallback `UNKNOWN`, kế thừa `series → season → episode`, lưu revision bất biến.
5. **Bước 4 (Analyze & Exception Review):** gửi `POST /api/dubbing/batches/plan` với `client_request_id` và `voice_mapping_revision`. Khi có `review-items`, chỉ hiện các cue `unknown`/`ambiguous`/`overlap`/`multi_turn` kèm ngữ cảnh ±1 và nút nghe clip speaker gốc; cho phép sửa theo cue hoặc theo cụm giọng (`PATCH /api/dubbing/jobs/:id/cues`).
6. **Bước 5–6 (Preview, Render & QC):** nút Preview tùy chọn (`POST /api/dubbing/jobs/:id/preview`), Approve (`POST /api/dubbing/batches/:id/approve`), theo dõi tiến độ realtime qua WS `dubbing`, xem `timing_report` (p50/p95/max start/end deviation, overrun/missing), `qc_report` (warnings, `credits` thực tế, `source_unchanged`), export `.vtt`/`.srt`, và nút *Confirm Publish / Rollback* tường minh.

---

## 4. Đặc tả UI Handover từ Flasharr sang Dubarr

### 4.1. Entry points trong Flasharr V3 UI (tái dùng component có sẵn)
- **Movie / TV / Episode detail:** `TitleManagementDeck.svelte`, `TVActionPanel.svelte`, `TVEpisodeList.svelte`, `TitleFilesPanel.svelte`, `MediaTracksBadges.svelte` (thêm badge trạng thái dub từ `POST /api/dubbing/probe-status` và nút *Dub Tiếng Việt*).
- **Library list / bulk / collection:** `LibraryItemMenu.svelte`, `BulkActionBar.svelte`, `frontend/src/routes/collection/[id]/+page.svelte` (mở handover cho `movie`, `episode`, `season`, `series`, `collection`).
- **Settings & health:** `IntegrationCards.svelte`, `settingsTabs.ts`, `SystemDoctorPanel.svelte`, `frontend/src/lib/features.ts` (ẩn/khóa UI khi `GET /api/capabilities` chưa có `"dubbing"`).
- **UI primitives & rules:** tái dùng `core-ui` (`Modal`, `Button`, `Badge`, `ErrorState`, `TabIndicator`); tuân thủ `scripts/frontend-fetch-allowlist.txt` và `scripts/frontend-size-allowlist.txt`.

### 4.2. Typed Handover Context (`DubbingHandoverContext`)
Object truyền từ trang/controller của Flasharr vào `DubbingHandoverModal.svelte` (hoặc drawer/route `/dubbing`):

```ts
export interface DubbingHandoverItem {
  library_movie_id?: number;
  library_series_id?: number;
  library_file_id: number;
  tmdb_id?: number;
  tvdb_id?: number;
  season_number?: number;
  episode_number?: number;
  canonical_path: string; // /data/media/{movies,tv}/...
  label: string;          // Chỉ hiển thị, ví dụ "S03E01"
  media_type: 'movie' | 'episode';
  audio_tracks: Array<{ index: number; codec: string; language?: string; title?: string }>;
  subtitle_tracks: Array<{ index: number; codec: string; language?: string; title?: string }>;
}

export interface DubbingHandoverContext {
  scope: 'movie' | 'episode' | 'season' | 'series' | 'collection';
  scope_ref: string; // vd: "tv:58:s03e01"
  title: string;
  items: DubbingHandoverItem[];
}
```

### 4.3. Luồng UI Handover 6 bước & State Machine

```mermaid
flowchart TD
    S1["1. Scope, Track & Policy"] --> S2["2. Subtitle Check\n(Local / Search / 503 / ASR)"]
    S2 --> S3["3. Roster & Voice Mapping\n(kế thừa + revision)"]
    S3 --> S4["4. Analyze Phase A\n& Review Ngoại lệ"]
    S4 --> S5["5. Preview tùy chọn\n& Approve Render"]
    S5 --> S6["6. Render, QC Report\n& Confirm Publish/Rollback"]
```

1. **Bước 1 — Scope, Track & Policy:** chọn `source_audio_track_id`, `source_subtitle_track_id`, chế độ nền (`demucs` / `ducking` / `voice_only`), `output_policy` (mặc định `mode: "new_file"`, `auto_publish: false`), và `review_mode` (`exceptions_only` / `auto` / `preview_required`).
2. **Bước 2 — Subtitle Check & Handover:** tái dùng pattern của `SubtitleModal.svelte` (`GET /api/subtitles/file/:file_id`, `POST /api/subtitles/search`). Bắt buộc phân biệt đủ 4 trạng thái:
   - Có sẵn embedded/sidecar → cho chọn dùng ngay.
   - Có ứng viên search → cho chọn tải (ưu tiên VI/EN có SDH).
   - **`503` provider timeout** → banner cảnh báo provider không khả dụng + nút *Thử lại* hoặc *Bật Whisper ASR* (không báo nhầm "không có phụ đề").
   - **`200 []` không có kết quả** → cho chọn chờ provider hoặc bật `enable_asr: true`.
3. **Bước 3 — Character Roster & Revisioned Voice Mapping:** sync credits → `PUT /api/dubbing/rosters/:scope_key`. Hiển thị badge **`Chưa xác minh xuất hiện`** (`appearance_verified: false`), hiển thị rõ vai ghép đã tách (`Morwenna Banks → Mummy Pig / Madame Gazelle`) và nhiều diễn viên gộp chung (`George Pig`). Dropdown chọn giọng Vibi có tìm kiếm/phân trang (`GET /api/dubbing/voices?provider=vibi`), kế thừa `Series → Season → Episode` kèm source revision, bắt buộc chọn chính sách **`UNKNOWN`** (`fallback_voice` giữ nhãn `UNKNOWN` hoặc `hold`), lưu `voice_mapping_revision` bất biến.
4. **Bước 4 — Phase A Analyze & Exception Review:** gửi `POST /api/dubbing/batches/plan` kèm `client_request_id` (disable nút tránh double-submit). Theo dõi tiến độ qua WS `dubbing`; nếu gặp `needs_gpu` hiển thị banner hold GPU rõ ràng (không giả lỗi code). Khi xong Phase A, chỉ liệt kê `review-items` (`unknown`, `ambiguous`, `overlap`, `multi_turn`) kèm ngữ cảnh ±1 cue và audio player `/api/dubbing/jobs/:id/speakers/:speaker_id.mp3` (qua session auth Flasharr); cho sửa 1 cue hoặc cả cụm (`PATCH /api/dubbing/jobs/:id/cues`), hiển thị tách biệt `machine_assignment` và `user_override`.
5. **Bước 5 — Preview tùy chọn & Approve:** gọi `POST /api/dubbing/jobs/:id/preview` hiển thị **`credits` thực tế** (không chặn bằng hard spending cap trái ý PO). Nút *Bắt đầu Render* gọi `POST /api/dubbing/batches/:id/approve`.
6. **Bước 6 — Render, QC Report & Delivery:** tiến độ per-cue qua WS. Nếu gặp `needs_tts_reconciliation` thì hiển thị trạng thái hold đối soát (**không** có nút auto-retry mù). Khi hoàn tất hiển thị `timing_report` (`start/end deviation p50/p95/max`, overrun/missing), `qc_report` (`unknown_count`, `source_unchanged`, cảnh báo rò nền Demucs), **`credits` thực tế** (không bịa USD cho Vibi), nút tải `.vtt`/`.srt`, và dialog xác nhận 2 bước cho *Publish / Rollback*.

### 4.4. Hard UI Guardrails (Cấm làm)
- **Không** gọi trực tiếp VM200 `:8787` từ browser; **không** lưu/in/truyền `DUBBING_API_KEY` vào store, log hay URL `?token=`.
- **Không** hiển thị `UNKNOWN` fallback là "đã nhận diện" và **không** hiển thị `confidence` chưa hiệu chuẩn như xác suất `%`.
- **Không** bịa tỷ giá USD cho Vibi; **không** có nút tự nạp credit hoặc blind retry khi `needs_tts_reconciliation`.
- **Không** tự ghi đè file gốc hoặc tự bật `auto_publish` mặc định.

---

## 5. Khoảng trống hợp đồng cần phối hợp phía Dubarr (Open Items)

Các điểm sau **hiện chưa có trên Dubarr V2**, cần thống nhất bổ sung trước khi hoàn thiện UI F4:
1. **Endpoint stream preview & output file:** Dubarr hiện có `POST /api/v1/jobs/{job_id}/preview` trả về `preview_path` trên disk VM200, nhưng **chưa có** `GET /api/v1/jobs/{job_id}/preview.mp3` và `GET /api/v1/jobs/{job_id}/output` để Flasharr proxy audio/video trực tiếp mà không phải mount shared volume.
2. **Mẫu nghe thử giọng Vibi trước Phase A:** `GET /api/v1/voices?provider=vibi` hiện trả `preview_url: null` cho cả 51 giọng. Đề xuất bổ sung route tạo/cache mẫu ngắn nếu UI muốn có nút *Nghe thử* ngay trên dropdown chọn giọng.
3. **Mở rộng enum `mix_mode`:** `BatchOptions.mix_mode` trong `models.py` hiện là `Literal["demucs", "ducking"]`; cần thêm `"voice_only"` (hiện `pipeline/mix.py` đã hỗ trợ nhánh voice-only).
4. **Live deploy phối hợp:** cần restart `media-dubbing.service` trên VM200 (nạp code V2 + `VIBI_SPENDING_MODE=uncapped` + `FLASHARR_API_KEY`) và rebuild/redeploy container `flasharr-v3` trên CT 112 (nạp 3 route `/credits` mới + code F1–F4).

---

## 6. Kiểm thử & Nghiệm thu bắt buộc phía Flasharr

1. **Auth & router-walk:** mọi route `/api/dubbing/*` mới và 3 route `/credits` trả `401` khi không có session/`X-Api-Key`, không trùng route trong `routes::table()`.
2. **Secret non-leakage:** `DUBBING_API_KEY` không xuất hiện trong API response, log, WS frame hay query string.
3. **Architecture check:** `scripts/check-architecture.sh` và `scripts/generate-api-types.sh` pass sạch.
4. **Unit & contract tests:**
   - 5-scope expansion tạo đúng ID tách biệt (không nhầm `tmdb_id` với `library_series_id`).
   - Mapping `503` subtitle search timeout không bị biến thành `[]` ("không có phụ đề").
   - Idempotency key `client_request_id` replay trả `200`, đổi payload trả `409`.
   - WS relay reconnect khi Dubarr restart.
5. **E2E pilot (Peppa Pig S03E01 — "Work and Play"):**
   - `library_series_id = 58`, `library_file_id = 1789`, `tmdb_series_id = 12225`, `tmdb_episode_id = 475852`.
   - Chạy trọn luồng chọn → credits → roster → voice mapping revision → subtitle check (`Subdl` 0 kết quả → chọn Whisper ASR) → analyze → review exception → render → QC → file mới (giữ nguyên SHA256 file nguồn).
