# Test Report — Knowmon (Cadence CX, Phase 11)

**Verification Date**: 2026-12-04 (rows marked 2026-12-03 were not repeated)

| Check | Command | Exit Code | Status | Observed Result |
| --- | --- | --- | --- | --- |
| Rust Format | `cargo fmt --check` | `0` | **PASS** | 0 diffs |
| Rust Check | `cargo check` | `0` | **PASS** | Clean compilation |
| Rust Strict Clippy | `cargo clippy --all-targets -- -D warnings` | `0` | **PASS** | 0 errors, 0 warnings |
| Rust Unit Tests | `cargo test` | `0` | **PASS** | `17 passed; 0 failed` |
| Frontend ESLint 9 | `npx eslint src` | `0` | **PASS** | 0 errors, 11 warnings |
| Frontend Unit Tests | `npm test` | `0` | **PASS** | `6 passed, 6 total` |
| Frontend Production Build | `npm run build` | `0` | **PASS** | Built `frontend/build` (`main.99f7fa56.js`) |
| `cargo audit` | `cargo audit --version` | `101` | **BLOCKED** | `cargo-audit` not installed on build host |
| API Smoke Test | `python backend-rs/tests/smoke.py` | `0` | **PASS** | `73/73` on an empty PostgreSQL 16 and MinIO. The release binary ran natively on Windows; the test admin was promoted in the database first, because the app has no first-admin setup |
| Rate Limit Through Proxy | 20 logins via `serve_spa.py`, each with a different `X-Forwarded-For` | - | **PASS** | `429` after the 12th request (limit set to 12/min) |
| Saved Settings | Save SMTP settings with quotes, `#`, `$` and `\`, restart backend | - | **PASS** | Same values returned after restart. A read-only container could write to a new `/app/config` volume |
| Data Repair Migration | Old-style audit and coaching rows, then migration `3` | - | **PASS** | Rows linked to the agent account and missing lists filled in |
| Failed Migration | Start against an incompatible `users` table | `1` | **PASS** | Backend logged the error and exited |
| Browser Check | Coaching, audit interaction, New Audit with a file | - | **PASS** | Pages rendered, all-NA audit refused, file stored, no console errors |
| Docker Image Build (current code) | `docker compose build` | `1` | **BLOCKED** | WSL could not resolve `registry-1.docker.io`, so the new images have not been built |
| Docker Compose Build & Up (2026-12-03, earlier code) | `docker compose build && docker compose up -d` | `0` | **PASS** | All four containers `Up (healthy)` in WSL2 Ubuntu |
| PostgreSQL Migrations & Seed (2026-12-03) | `SELECT version, success FROM _sqlx_migrations` | `0` | **PASS** | Migrations `1` (`t`) & `2` (`t`) applied; `31` relations created; `PID0053_001` (`SM FORM`) seeded |
| Backup & Restore (2026-12-03) | `pg_dump -Fc` + `pg_restore` into `knowmon_restore_test` | `0` | **PASS** | 80 KB dump created & restored; `qa_forms_restored = 3` |
| Live Auth, RBAC, Rate Limit & CSP (2026-12-03) | `live_verify.sh` against `http://127.0.0.1:3005` | `0` | **PASS** | `DEV_LOGIN` rejected (`404`), disabled user (`403`), 5-fail lockout (`429`), refresh rotation (`200`), reuse (`401`), logout revocation (`401`), agent RBAC (`403`), rate limit (`429`), `script-src 'self'`, restart persistence (`ready`) |
| Live AD/LDAP Server, Playwright E2E, Perf | — | — | **NOT TESTED** | No live AD/LDAP directory server, Playwright 15-workflow suite, or 1M-row load test executed |
