# Knowmon (Cadence CX)

> Enterprise Quality Assurance, Audit Operations, Knowledge Management, and Agent Training platform.

## About

**Knowmon (Cadence CX)** is a single-organization enterprise QA & Knowledge platform designed for contact-center and operations teams. It consolidates interaction auditing, rubric-driven QA scoring, automated sampling, calibration, coaching workflows, dispute resolution, governed knowledge bases, decision trees, and agent training into a hardened Docker Compose stack.

## Architecture & Tech Stack

| Layer | Technology |
| --- | --- |
| **Frontend** | React 19, React Router 7, Tailwind CSS, Radix UI, Recharts, served by unprivileged Nginx (`nginxinc/nginx-unprivileged:alpine`) |
| **Backend** | Rust (`cadence-cx-server`), Axum, Tokio, SQLx |
| **Database** | PostgreSQL 16 (versioned SQLx migrations + JSONB & normalized relational tables) |
| **Object Storage** | MinIO (S3-compatible internal storage for audio, documents, and attachments) |
| **Authentication** | Active Directory / LDAPS, local password fallback, JWT + refresh-token rotation, session revocation, 5-attempt lockout |
| **Deployment** | Docker Compose (`postgres`, `minio`, `backend`, `frontend`) with internal bridge networking (`knowmon-internal`) |

## Key Modules

- **Quality Assurance**: QA Forms (including `SM FORM` / `PID0053_001`), QA Operations (Audit Reports, Auto Sampling, Coverage, Queue, Policies), Calibration, Coaching, and Disputes.
- **Performance**: monthly Bottom Quartile (BQ) report per process: agents with 5+ audits ranked by average QA score, lowest 25% flagged, repeat BQ marked, months frozen as snapshots. Team leads see their own team (set on Users & Roles, or from the directory's `manager` attribute).
- **Knowledge & Training**: Knowledge Hub, Knowledge Governance, Decision Trees, Training courses & quizzes, and Customer Self-Service Portal.
- **Administration & Security**: Users & Roles (12-role RBAC), Active Directory / LDAP & Digest integration, sliding-window API rate limiting (`429` + `Retry-After`), strict CSP (`script-src 'self'`), and audit logging.

## Quick Start (Docker Compose)

1. **Create `.env`** at the repository root:
   ```bash
   cat > .env <<EOF
   APP_ENV=production
   FRONTEND_PORT=3005
   POSTGRES_DB=knowmon
   POSTGRES_USER=knowmon
   POSTGRES_PASSWORD=$(openssl rand -hex 24)
   MINIO_ROOT_USER=knowmon_minio
   MINIO_ROOT_PASSWORD=$(openssl rand -hex 24)
   LDAP_JWT_SECRET=$(openssl rand -hex 32)
   CORS_ORIGINS=https://qa.company.com,http://localhost:3005
   TRUSTED_PROXY_HOPS=1
   DEV_LOGIN=false
   SEED_DEMO_DATA=false
   EOF
   chmod 600 .env
   ```
   Set `TRUSTED_PROXY_HOPS=2` when a TLS proxy or load balancer sits in front of the bundled Nginx; otherwise every user shares one rate limit.

2. **Optional — Active Directory / LDAP**:
   ```env
   LDAP_URL=ldaps://your-dc.company.local:636
   LDAP_BASE_DN=DC=company,DC=local
   LDAP_BIND_DN=CN=ldap,CN=Users,DC=company,DC=local
   LDAP_BIND_PASSWORD=your_bind_password
   LDAP_USER_FILTER=(&(objectclass=user)(sAMAccountName={u}))
   ```

3. **Build & Start**:
   ```bash
   docker compose build backend frontend
   docker compose up -d
   ```

4. **Verify Health**:
   ```bash
   docker compose ps
   curl -fsS http://127.0.0.1:${FRONTEND_PORT:-3005}/api/health/ready
   ```

## Documentation & Verification Reports

- [ARCHITECTURE.md](./ARCHITECTURE.md) — System architecture & component overview
- [DATABASE_DESIGN.md](./DATABASE_DESIGN.md) — PostgreSQL schema & migrations (`backend-rs/migrations/`)
- [DOCKER_DEPLOYMENT_GUIDE.md](./DOCKER_DEPLOYMENT_GUIDE.md) — Production Docker setup & operations
- [SECURITY_AUDIT.md](./SECURITY_AUDIT.md) & [SECURITY_REMEDIATION.md](./SECURITY_REMEDIATION.md) — Security controls & hardening
- [TEST_REPORT.md](./TEST_REPORT.md) & [BACKUP_RESTORE_REPORT.md](./BACKUP_RESTORE_REPORT.md) — Automated & live Docker verification results
- [PRODUCTION_READINESS_CHECKLIST.md](./PRODUCTION_READINESS_CHECKLIST.md) — Release gates & sign-off status
- [AGENTS.md](./AGENTS.md) — Repository coding standards & NASA Power of 10 guidelines
