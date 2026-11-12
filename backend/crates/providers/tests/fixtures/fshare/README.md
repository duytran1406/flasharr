# Fshare fixtures

**All files here are reconstructed, not recorded.** No recording of real Fshare responses was available when task M2-1 was done. Each file was built from the fields the legacy code reads (`specs/fshare.md` section 4 and the legacy `providers/fshare/host.rs`), with placeholder values.

| File | Endpoint | Built from |
|---|---|---|
| `api_login_ok.json` | `POST api.fshare.vn/api/user/login` | legacy reads `code`, `msg`, `session_id`, `token` |
| `api_login_refused.json` | same | legacy only checks `code != 200`; the code and message values are placeholders |
| `user_get_vip.json`, `user_get_free.json` | `GET api.fshare.vn/api/user/get` | legacy reads `account_type`, `level`, `expire_vip`, `traffic_used` |
| `session_download_ok.json` | `POST api.fshare.vn/api/session/download` | legacy reads `location` |
| `file_info_ok.json`, `file_info_missing.json` | `GET www.fshare.vn/api/v3/files/folder?linkcode=` | legacy reads `current.name`, `current.size` (number or string) and `status == 404` |
| `web_login_page.html`, `web_profile.html`, `web_file_page.html` | `/site/login`, `/account/profile`, `/file/<code>` | legacy reads only the `csrf-token` meta tag |
| `web_login_refused.html` | `POST /site/login` answering 200 | legacy treats a body containing `LoginForm[email]` as refused |
| `web_download.json`, `web_download.html` | `POST /download/get` | legacy reads JSON `url`, else the first `https://download` link in HTML |

Rules: no real email, password, token, session id, cookie or link code. Session ids and tokens in the fake server are derived from the test email, so tests can tell accounts apart.

Replace a file with a sanitized recording when one becomes available, and remove it from this table's "reconstructed" status.
