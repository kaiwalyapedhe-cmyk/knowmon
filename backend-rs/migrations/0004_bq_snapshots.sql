-- 0004_bq_snapshots.sql
-- Monthly bottom-quartile (BQ) snapshots, and the indexes the Performance report reads by.

CREATE TABLE IF NOT EXISTS bq_snapshots (seq bigserial PRIMARY KEY, id text, data jsonb NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS "bq_snapshots_id_key" ON bq_snapshots (id) WHERE id IS NOT NULL;
CREATE INDEX IF NOT EXISTS "bq_snapshots_data_gin" ON bq_snapshots USING gin (data jsonb_path_ops);

-- Agents are matched to team leads; reports read a process's audits by month.
CREATE INDEX IF NOT EXISTS users_team_lead_idx ON users ((data ->> 'team_lead_id'));
CREATE INDEX IF NOT EXISTS interactions_form_created_idx ON interactions ((data ->> 'form_id'), (data ->> 'created_at'));
