-- 0003_repair_audit_links.sql
-- Audit Form submissions used to store the agent's email as agent_id (so agents could not see
-- their own records) and created coaching/interaction records without the lists the UI reads.

-- Link audit interactions and their coaching sessions to the agent's account.
UPDATE interactions i
SET data = jsonb_set(i.data, '{agent_id}', u.data -> 'user_id')
FROM users u
WHERE i.data ->> 'source' = 'audit_form'
  AND coalesce(i.data ->> 'agent_id', '') <> ''
  AND coalesce(u.data ->> 'user_id', '') <> ''
  AND lower(i.data ->> 'agent_id') IN (lower(u.data ->> 'email'), lower(u.data ->> 'username'));

UPDATE coaching c
SET data = jsonb_set(c.data, '{agent_id}', u.data -> 'user_id')
FROM users u
WHERE c.id LIKE 'coach-%'
  AND coalesce(c.data ->> 'agent_id', '') <> ''
  AND coalesce(u.data ->> 'user_id', '') <> ''
  AND lower(c.data ->> 'agent_id') IN (lower(u.data ->> 'email'), lower(u.data ->> 'username'));

-- Agent IDs that match no account are unlinked; the agent's name is kept.
UPDATE coaching c
SET data = jsonb_set(c.data, '{agent_id}', '""')
WHERE c.id LIKE 'coach-%'
  AND NOT EXISTS (SELECT 1 FROM users u WHERE u.data ->> 'user_id' = c.data ->> 'agent_id');

-- Fill in the fields the pages expect (existing values win).
UPDATE coaching
SET data = jsonb_build_object(
        'focus', coalesce(data ->> 'reason', 'Audit follow-up'),
        'notes', '',
        'scheduled_for', '',
        'action_items', '[]'::jsonb,
        'article_ids', '[]'::jsonb,
        'course_ids', '[]'::jsonb,
        'coach_id', coalesce(data ->> 'created_by', ''),
        'coach_name', ''
    ) || data
    || CASE WHEN data ->> 'status' = 'open' THEN '{"status": "scheduled"}'::jsonb ELSE '{}'::jsonb END
WHERE id LIKE 'coach-%';

UPDATE interactions
SET data = jsonb_build_object(
        'form_name', coalesce(data ->> 'process_name', ''),
        'auto_failed', coalesce(data -> 'fatal', 'false'::jsonb),
        'criteria_results', '[]'::jsonb,
        'compliance_flags', '[]'::jsonb,
        'strengths', '[]'::jsonb,
        'improvements', '[]'::jsonb,
        'recommended_article_ids', '[]'::jsonb,
        'summary', ''
    ) || data
WHERE data ->> 'source' = 'audit_form';
