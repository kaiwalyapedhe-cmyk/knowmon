-- 0001_initial_schema.sql
-- Versioned baseline schema for Cadence CX / Knowmon PostgreSQL store.

CREATE TABLE IF NOT EXISTS users (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS interactions (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS qa_forms (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS qa_form_versions (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS qa_sampling_policies (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS qa_assignments (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS score_audit (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS calibrations (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS articles (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS article_versions (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS kb_feedback (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS kb_audit (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS kb_searches (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS trees (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS courses (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS attempts (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS coaching (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS digest_logs (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS cron_runs (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS ldap_failures (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS transmon_audits (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS transmon_sampling (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS auth_sessions (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE TABLE IF NOT EXISTS audit_logs (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);

CREATE INDEX IF NOT EXISTS transmon_audits_audit_id_idx ON transmon_audits ((data ->> 'Audit Id'));
CREATE INDEX IF NOT EXISTS transmon_audits_form_id_idx ON transmon_audits ((data ->> 'Form Id'));
CREATE INDEX IF NOT EXISTS auth_sessions_user_idx ON auth_sessions ((data ->> 'user_id'), (data ->> 'revoked'));
CREATE INDEX IF NOT EXISTS audit_logs_at_idx ON audit_logs ((data ->> 'at') DESC);
