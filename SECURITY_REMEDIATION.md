# Security Remediation Log — Phase 11

## Completed Remediations
1. **Global API Rate Limiting (`backend-rs/src/rate_limit.rs`, `main.rs`)**
   - Added configurable per-IP, per-category sliding-window rate limiting (`RATE_LIMIT_AUTH_PER_MIN=20`, `RATE_LIMIT_UPLOAD_PER_MIN=30`, `RATE_LIMIT_AI_PER_MIN=30`, `RATE_LIMIT_EXPORT_PER_MIN=60`, `RATE_LIMIT_GENERAL_PER_MIN=300`) returning HTTP `429` with `Retry-After`.
   - Verified with unit test `rate_limit::tests::rate_limiter_blocks_after_limit`.

2. **Strict Content Security Policy (`main.rs`, `frontend/nginx.conf`, `frontend/public/index.html`, `frontend/.env`)**
   - Removed `'unsafe-inline'` from `script-src` (`script-src 'self'; object-src 'none'; base-uri 'self';`).
   - Removed third-party inline/external scripts from `frontend/public/index.html` and set `INLINE_RUNTIME_CHUNK=false` in `frontend/.env`.
   - Verified `frontend/build/index.html` contains only external `/static/js/main.*.js`.

3. **Deferred Scope Cleanup (`auth_ldap.rs`)**
   - Removed `/api/auth/mfa/status` readiness endpoint and `mfa_enabled` field so no misleading MFA claim exists; MFA and multi-tenancy are documented as deferred.

4. **Frontend Linting (`frontend/eslint.config.mjs`, `frontend/package.json`)**
   - Configured ESLint 9 flat config and added `"lint": "eslint src"` + Jest unit test (`src/lib/api.test.js`).

5. **Missing login checks (`qa.rs`, `misc.rs`, `kb.rs`)**
   - `GET /qa-forms`, `GET /trees`, `GET /trees/:id`, `POST /trees/:id/run` and `GET /kb/categories` now require a signed-in member.

6. **Rate-limit bypass (`rate_limit.rs`)**
   - The client address is taken from the entries written by our own proxies (`TRUSTED_PROXY_HOPS`), not from the caller-supplied start of `X-Forwarded-For`.

7. **Recordings sent to an external service (`storage.rs`)**
   - Recordings and attachments are stored in MinIO. The hosted integration proxy is used only when `INTEGRATION_PROXY_URL` is set.

8. **Client-supplied audit scores (`audit_score.rs`, `routes/audits.rs`)**
   - Scores, fatal status, author and audit id are set by the server from the form definition and answers.
