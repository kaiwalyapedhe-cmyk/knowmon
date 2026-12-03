-- 0002_relational_constraints_and_audit.sql
-- Normalized enterprise hierarchy & referential integrity tables with soft-delete and audit timestamps.

CREATE TABLE IF NOT EXISTS organizations (
    id text PRIMARY KEY,
    name text NOT NULL,
    slug text NOT NULL UNIQUE,
    active boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE TABLE IF NOT EXISTS clients (
    id text PRIMARY KEY,
    org_id text NOT NULL REFERENCES organizations(id) ON DELETE RESTRICT,
    name text NOT NULL,
    code text NOT NULL,
    active boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (org_id, code)
);

CREATE TABLE IF NOT EXISTS sites (
    id text PRIMARY KEY,
    client_id text NOT NULL REFERENCES clients(id) ON DELETE RESTRICT,
    name text NOT NULL,
    timezone text NOT NULL DEFAULT 'Asia/Kolkata',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE TABLE IF NOT EXISTS teams (
    id text PRIMARY KEY,
    site_id text NOT NULL REFERENCES sites(id) ON DELETE RESTRICT,
    name text NOT NULL,
    lead_user_id text,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE TABLE IF NOT EXISTS processes (
    id text PRIMARY KEY,
    client_id text NOT NULL REFERENCES clients(id) ON DELETE RESTRICT,
    name text NOT NULL,
    code text NOT NULL,
    active boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (client_id, code)
);

CREATE TABLE IF NOT EXISTS security_audit_trail (
    seq bigserial PRIMARY KEY,
    id text NOT NULL UNIQUE,
    category text NOT NULL,
    event text NOT NULL,
    actor text NOT NULL,
    org_id text,
    detail text NOT NULL DEFAULT '',
    at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS clients_org_idx ON clients (org_id) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS sites_client_idx ON sites (client_id) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS teams_site_idx ON teams (site_id) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS processes_client_idx ON processes (client_id) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS security_audit_trail_at_idx ON security_audit_trail (at DESC);
