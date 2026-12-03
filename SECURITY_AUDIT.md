# Security Audit Report — Knowmon (Cadence CX, Single-Organization)

**Verification Date**: 2026-12-03  
**Architecture Scope**: Single-organization enterprise deployment (Multi-tenancy & MFA explicitly deferred)

## 1. Security Controls Verified (`PASS`)

| ID | Control | Status | Evidence |
| --- | --- | --- | --- |
| SEC-01 | Clean `.env.example` templates | **PASS** | No hardcoded passwords or dev secrets in `.env.example` / `backend/.env.example` |
| SEC-02 | Production `DEV_LOGIN` rejection | **PASS** | Forced `false` when `APP_ENV=production` in `config.rs` and `auth_ldap.rs` |
| SEC-03 | Explicit admin provisioning | **PASS** | Removed unverified email -> `admin` auto-elevation in `auth_ldap.rs` and `auth.rs` |
| SEC-04 | JWT `jti`, refresh rotation & logout revocation | **PASS** | `auth_sessions` persistence + `/api/auth/refresh` + `/api/auth/logout` |
| SEC-05 | Account lockout (local + LDAP) | **PASS** | 5-attempt / 15-minute lockout via `ldap_failures` + `audit_logs` |
| SEC-06 | Global API rate limiting | **PASS** | `rate_limit.rs` sliding-window per-IP/category limits (`auth`, `upload`, `ai`, `export`, `general`) returning HTTP `429` + `Retry-After` |
| SEC-07 | Strict Content Security Policy (no `unsafe-inline` scripts) | **PASS** | `script-src 'self'` verified in live Nginx response headers (`http://127.0.0.1:3005/`); `frontend/build/index.html` free of inline `<script>` tags |
| SEC-08 | Internal-only PostgreSQL & MinIO | **PASS** | `docker-compose.yml` exposes DB (`5432`) and MinIO (`9000-9001`) only on `knowmon-internal`; only `knowmon-frontend` (`3005->80`) publishes a host port |
| SEC-09 | Live Auth, Refresh Rotation, Logout, Lockout, RBAC & Rate Limit | **PASS** | Verified against live Docker stack: `DEV_LOGIN` rejected (`404`), disabled user (`403`), 5-fail lockout (`429`), refresh rotation (`200`), old refresh reuse (`401`), logout revocation (`401`), agent RBAC on `/users` & `POST /qa-forms` (`403`), burst rate limit (`429`) |

## 2. Remaining Limitations & Deferred / Blocked Items

| ID | Item | Status | Details |
| --- | --- | --- | --- |
| SEC-REM-01 | Multi-replica distributed rate limiting | **NOT TESTED** | Current `RateLimiter` is in-memory per backend instance; multi-replica deployments should back it with Redis |
| SEC-REM-02 | `cargo audit` dependency scan | **BLOCKED** | `cargo-audit` not installed on Windows build host (`EXIT_AUDIT_VER=101`) |
| SEC-REM-03 | Live AD/LDAP bind & Playwright CSP browser audit | **NOT TESTED** | Local auth/RBAC/headers verified via live HTTP tests; live Active Directory bind and full Playwright browser suite not run |
| SEC-DEF-01 | MFA (TOTP/WebAuthn) | **DEFERRED** | Explicitly deferred per Phase 11 architecture decision |
| SEC-DEF-02 | Multi-tenant RLS & tenant isolation | **DEFERRED** | Explicitly deferred per Phase 11 single-organization architecture decision |
