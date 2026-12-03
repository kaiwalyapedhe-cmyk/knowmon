# Release Notes — Knowmon (Cadence CX) Enterprise Production Consolidation

## Highlights
1. **Rust + PostgreSQL Architecture Consolidation (`backend-rs/`)**
   - Ported the Transmon / CadenceCX Audit Report & Auto-Sampling suite (`backend-rs/src/routes/transmon.rs`) including CSV/Excel import, CSV export, metadata, and sampling batch persistence.
   - Added `SM FORM (PID0053_001)` rubric and `form_id`/`process_name` support in `qa_forms`.
   - Switched `sqlx` to `runtime-tokio-native-tls` for cross-platform builds.

2. **Authentication, RBAC & Security Hardening**
   - Disabled `DEV_LOGIN` in production (`APP_ENV=production`) and enforced `LDAP_JWT_SECRET` strength validation at startup.
   - Removed automatic `admin` elevation based on email address in LDAP and Clerk flows.
   - Added `jti` session tracking, refresh-token rotation (`/api/auth/refresh`), logout revocation (`/api/auth/logout`), active session listing (`/api/auth/sessions`), and MFA readiness (`/api/auth/mfa/status`).
   - Applied 5-attempt / 15-minute brute-force lockout to both local password and LDAP logins, plus `audit_logs` recording.
   - Expanded RBAC to 12 enterprise roles (`super_admin`, `org_admin`, `admin`, `client_admin`, `ops_manager`, `qa_manager`, `qa_auditor`, `team_lead`, `trainer`, `knowledge_manager`, `auditor`, `agent`).
   - Added security HTTP headers (`CSP`, `X-Frame-Options`, `X-Content-Type-Options`, `Referrer-Policy`, `Permissions-Policy`, `HSTS`), `x-request-id` correlation IDs, and 30 MB body limit.

3. **Database Migrations & Observability**
   - Added versioned SQLx migrations (`backend-rs/migrations/0001_initial_schema.sql`, `0002_relational_constraints_and_audit.sql`).
   - Added `/api/health`, `/api/health/live`, `/api/health/ready`, and `/api/metrics` (Prometheus format).

4. **Docker Productionization**
   - Multi-stage non-root `backend-rs/Dockerfile`, hardened `frontend/nginx.conf`, and `docker-compose.yml` (Rust API + PostgreSQL + MinIO + Nginx, internal-only DB/object storage).
