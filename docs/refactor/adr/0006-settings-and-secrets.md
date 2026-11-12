# 0006. Settings and secrets

## Context
The legacy backend keeps settings as loose key and value rows, and stores `fshare_password` and `qbittorrent_password` in plaintext in the `settings` table (AUDIT R7). Other secrets sit in environment files on the host. `specs/settings-auth.md` lists every key.

## Decision
1. **Typed sections.** Settings are grouped into sections, each a Rust struct with defaults, stored as one JSON document per section in `settings`. Reading returns the struct; an unknown or invalid field is rejected on write.
2. **Secrets are separate.** Passwords, API keys, tokens and add-on URLs that carry a token are stored in `secrets`, encrypted with AES-256-GCM, each value with its own random nonce. The API never returns a secret, only whether it is set.
3. **The key.** A 32-byte key is read from the environment variable `FLASHARR_SECRET_KEY` (64 hex characters, which needs no extra decoding crate) if set; otherwise from the file `secret.key` in the data directory, which is created with 32 random bytes and mode `0600` on first start. A key file of any other length is refused.
4. **Change notification.** Writing a section publishes a `settings` event naming the section, so the plugin registry rebuilds only what changed (record 0007).
5. **Never logged.** Types that hold a secret do not implement `Debug` or `Display` with the value.

## Reasons
- A typed section fails at the edge, where the user can be told, not deep in a provider at use time.
- Encryption at rest keeps secrets out of database backups and out of anyone's `sqlite3` session. It does not protect against someone who can read both the database and the key file; with the key in an environment variable the two can be kept apart.
- The legacy backend already depends on `aes-gcm` 0.10, so no new cryptography crate is introduced.

## Consequences
- Losing the key makes stored secrets unreadable. The server then starts, reports every affected plugin as "credentials missing" and asks for them again. It does not crash and does not delete anything.
- Backups must include `secret.key` or the environment variable to be restorable.
- The staging seed script (M1-11) writes secrets through the settings API, so they are encrypted with staging's own key.

## Checked against
- `backend-legacy/Cargo.toml`: `aes-gcm = "0.10"`, `argon2 = "0.5"`.
- Not checked: the `aes-gcm` API details. Task M1-4 follows its documentation and tests encryption, decryption with a wrong key, and a tampered value.
