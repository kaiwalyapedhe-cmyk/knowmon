# Database Design — Knowmon (Cadence CX)

## 1. Authoritative Engine
**PostgreSQL 16** accessed via **SQLx 0.8** (`PgPool`, max connections configurable via `DB_POOL_MAX`, 10s acquire timeout).

## 2. Schema & Versioned Migrations (`backend-rs/migrations/`)
Migrations are embedded and executed at startup via `sqlx::migrate!("./migrations").run(&db)`:

### `0001_initial_schema.sql`
Creates 24 `jsonb`-backed entity tables (`seq bigserial PRIMARY KEY`, `id text`, `data jsonb NOT NULL`) with unique `id` indexes, GIN indexes (`jsonb_path_ops`), and expression indexes:
- Core: `users`, `interactions`, `qa_forms`, `qa_form_versions`, `qa_sampling_policies`, `qa_assignments`, `score_audit`, `calibrations`
- Knowledge & L&D: `articles`, `article_versions`, `kb_feedback`, `kb_audit`, `kb_searches`, `trees`, `courses`, `attempts`, `coaching`
- Transmon / CadenceCX Ops: `transmon_audits`, `transmon_sampling`
- Auth & Operations: `auth_sessions`, `audit_logs`, `ldap_failures`, `digest_logs`, `cron_runs`

### `0002_relational_constraints_and_audit.sql`
Establishes normalized relational enterprise hierarchy tables with foreign keys, unique constraints, soft-delete (`deleted_at`), and audit timestamps (`created_at`, `updated_at`):
- `organizations (id PK, name, slug UNIQUE, active, created_at, updated_at, deleted_at)`
- `clients (id PK, org_id FK -> organizations, name, code, active, ..., UNIQUE(org_id, code))`
- `sites (id PK, client_id FK -> clients, name, timezone, ...)`
- `teams (id PK, site_id FK -> sites, name, lead_user_id, ...)`
- `processes (id PK, client_id FK -> clients, name, code, active, ..., UNIQUE(client_id, code))`
- `security_audit_trail (seq PK, id UNIQUE, category, event, actor, org_id, detail, at)`

### `0003_repair_audit_links.sql`
Data repair for Audit Form submissions: links their interactions and coaching sessions to the agent's `user_id`, and fills in the list fields the pages expect.

A failed migration is fatal: the backend logs it and exits.

### `0004_bq_snapshots.sql`
Adds `bq_snapshots` (one frozen Bottom Quartile ranking per process and month, id `bq-<form>-<YYYY-MM>`) and indexes on `users.team_lead_id` and on interactions by form and date. Users gain `team_lead_id` and `team_lead_source` (`manual` or `directory`).

## 3. Query & Pagination Hardening
- All SQL predicates in `backend-rs/src/db.rs` use parameterized `$1..$N` bindings (SQL injection safe).
- `db::Query` supports `.limit()` and `.offset()` for bounded SQL pagination.
- Projection exclusions (`{"password_hash": 0}`, `{"refresh_hash": 0}`) are stripped before serialization.
