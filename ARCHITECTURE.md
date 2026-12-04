# Knowmon (Cadence CX) — Single-Organization Production Architecture

## 1. Architecture Decision
Knowmon operates as a **SINGLE-ORGANIZATION enterprise application** backed by **Rust (Axum + Tokio + SQLx) + PostgreSQL 16**, **MinIO** (S3-compatible media storage), and a **React** SPA served behind **Nginx** in Docker Compose.
- **Multi-tenancy & PostgreSQL RLS**: Explicitly **deferred** to a future phase. Standard organization/client/site/team/process master tables (`0002_relational_constraints_and_audit.sql`) are retained for business workflows, with organization-wide RBAC enforced at the API layer.
- **MFA (TOTP/WebAuthn)**: Explicitly **deferred** to a future phase. Normal LDAP and local password login flows operate without MFA blocking.

## 2. Production Runtime Stack
| Layer | Technology | Container | Notes |
| --- | --- | --- | --- |
| Reverse Proxy & SPA | Nginx (`nginx:alpine`) | `frontend` | Serves React production build (`frontend/build`); proxies `/api/*` to `backend:8050`; strict `script-src 'self'` CSP |
| Backend API | Rust (`cadence-cx-server`, Axum 0.7, SQLx 0.8) | `backend` | Non-root `appuser`, `read_only: true`, global per-IP rate limiter, graceful shutdown |
| Database | PostgreSQL 16 (`postgres:16-alpine`) | `postgres` | Internal network only; SQLx migrations (`0001`, `0002`) |
| Object Storage | MinIO (S3-compatible) | `minio` | Internal network only; persistent `minio_data` volume. Holds call recordings and audit attachments (`backend-rs/src/storage.rs`, AWS SigV4); the backend creates the bucket |

## 3. Legacy Services
- `backend/` (Python FastAPI) is retained only as legacy reference; all active routes including Transmon/CadenceCX Audit Reports & Auto-Sampling are consolidated in `backend-rs/`.
- MongoDB is retired from `docker-compose.yml`.
