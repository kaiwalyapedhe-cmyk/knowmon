# Test Report — Knowmon (Cadence CX, Phase 11)

**Verification Date**: 2026-12-03

| Check | Command | Exit Code | Status | Observed Result |
| --- | --- | --- | --- | --- |
| Rust Format | `cargo fmt --check` | `0` | **PASS** | 0 diffs |
| Rust Check | `cargo check` | `0` | **PASS** | Clean compilation |
| Rust Strict Clippy | `cargo clippy --all-targets -- -D warnings` | `0` | **PASS** | 0 errors, 0 warnings |
| Rust Unit Tests | `cargo test` | `0` | **PASS** | `5 passed; 0 failed` (includes `rate_limiter_blocks_after_limit`) |
| Frontend ESLint 9 | `npm run lint` | `0` | **PASS** | 0 errors (9 warnings in legacy UI files) |
| Frontend Unit Tests | `npm test` | `0` | **PASS** | `1 passed, 1 total` (`src/lib/api.test.js`) |
| Frontend Production Build | `npm run build` | `0` | **PASS** | Built `frontend/build` (`main.7751ea45.js`, zero inline scripts) |
| `cargo audit` | `cargo audit --version` | `101` | **BLOCKED** | `cargo-audit` not installed on build host |
| Docker Compose Build & Up | `docker compose build && docker compose up -d` | `0` | **PASS** | `knowmon-backend`, `knowmon-frontend`, `knowmon-minio`, `knowmon-postgres` all `Up (healthy)` in WSL2 Ubuntu |
| PostgreSQL Migrations & Seed | `SELECT version, success FROM _sqlx_migrations` | `0` | **PASS** | Migrations `1` (`t`) & `2` (`t`) applied; `31` relations created; `PID0053_001` (`SM FORM`) seeded |
| Backup & Restore | `pg_dump -Fc` + `pg_restore` into `knowmon_restore_test` | `0` | **PASS** | 80 KB dump created & restored; `qa_forms_restored = 3` |
| Live Auth, RBAC, Rate Limit & CSP | `live_verify.sh` against `http://127.0.0.1:3005` | `0` | **PASS** | `DEV_LOGIN` rejected (`404`), disabled user (`403`), 5-fail lockout (`429`), refresh rotation (`200`), reuse (`401`), logout revocation (`401`), agent RBAC (`403`), rate limit (`429`), `script-src 'self'`, restart persistence (`ready`) |
| Live AD/LDAP Server, Playwright E2E, Perf | — | — | **NOT TESTED** | No live AD/LDAP directory server, Playwright 15-workflow suite, or 1M-row load test executed |
