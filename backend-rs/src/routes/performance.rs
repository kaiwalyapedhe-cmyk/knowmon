//! Performance: the monthly bottom-quartile (BQ) report per process, and its frozen snapshots.
//!
//! Managers see every agent; team leads see only the agents linked to them
//! (`users.team_lead_id`). Agents do not see the report. Ranks are always worked out across the
//! whole process, so a team lead's view shows the same ranks and cut-off as everyone else's.

use crate::auth::{ensure_role, role_of, sha256_hex, Member};
use crate::bq::{self, Audit};
use crate::db::{self, Query as DbQuery};
use crate::error::{ApiResult, AppError};
use crate::state::AppState;
use crate::util::{as_doc, doc_bool, doc_f64, doc_str, now, parse_iso, Document};
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// Roles that may open the BQ report.
const VIEW_ROLES: [&str; 7] = [
    "super_admin",
    "org_admin",
    "admin",
    "client_admin",
    "ops_manager",
    "qa_manager",
    "team_lead",
];
/// Roles that may freeze a month.
const MANAGE_ROLES: [&str; 6] = [
    "super_admin",
    "org_admin",
    "admin",
    "client_admin",
    "ops_manager",
    "qa_manager",
];
const MAX_FORMS: i64 = 200;
const MAX_SNAPSHOTS: i64 = 500;
const MAX_TEAM: i64 = 5000;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/performance/bq", get(get_report))
        .route(
            "/performance/bq/snapshots",
            get(list_snapshots).post(create_snapshot),
        )
        .route("/cron/bq-snapshot", post(cron_snapshot))
}

#[derive(Debug, Deserialize)]
struct MonthIn {
    form_id: String,
    month: String,
}

#[derive(Debug, Deserialize)]
struct SnapshotsQuery {
    form_id: Option<String>,
}

fn check_month(month: &str) -> ApiResult<(DateTime<Utc>, DateTime<Utc>)> {
    let bounds = bq::month_bounds(month.trim())
        .ok_or_else(|| AppError::bad("Month must be written YYYY-MM"))?;
    debug_assert!(bounds.0 < bounds.1);
    debug_assert_eq!(month.trim().len(), 7);
    Ok(bounds)
}

async fn find_form(st: &AppState, form_id: &str) -> ApiResult<Document> {
    if form_id.trim().is_empty() {
        return Err(AppError::bad("Choose a process"));
    }
    let form = db::find_one(
        &st.db,
        "qa_forms",
        as_doc(json!({ "$or": [{ "id": form_id.trim() }, { "form_id": form_id.trim() }] })),
    )
    .await?
    .ok_or_else(|| AppError::not_found("Process not found"))?;
    debug_assert!(!doc_str(&form, "id").is_empty() || !doc_str(&form, "form_id").is_empty());
    debug_assert!(form.contains_key("id") || form.contains_key("form_id"));
    Ok(form)
}

/// Interactions point at a form by its `id` or, for Audit Form submissions, its `form_id`.
fn form_keys(form: &Document) -> Vec<Value> {
    let mut keys: Vec<Value> = Vec::with_capacity(2);
    for key in [doc_str(form, "id"), doc_str(form, "form_id")] {
        if !key.is_empty() && !keys.contains(&Value::String(key.clone())) {
            keys.push(Value::String(key));
        }
    }
    debug_assert!(keys.len() <= 2);
    debug_assert!(keys
        .iter()
        .all(|k| k.as_str().is_some_and(|s| !s.is_empty())));
    keys
}

fn form_key(form: &Document) -> String {
    let id = doc_str(form, "id");
    let key = if id.is_empty() {
        doc_str(form, "form_id")
    } else {
        id
    };
    debug_assert!(key.len() <= 512);
    debug_assert!(!key.contains('\n'));
    key
}

/// Scored audits of a process in `[start, end)`, the number not linked to an agent account,
/// and whether the read was cut short at `bq::MAX_AUDITS`.
async fn load_audits(
    st: &AppState,
    form: &Document,
    (start, end): (DateTime<Utc>, DateTime<Utc>),
) -> ApiResult<(Vec<Audit>, usize, bool)> {
    debug_assert!(start < end);
    // Coarse text filter with a day of margin; the exact bounds are checked on parsed times.
    let filter = as_doc(json!({
        "status": "scored",
        "form_id": { "$in": form_keys(form) },
        "created_at": {
            "$gte": (start - Duration::days(1)).format("%Y-%m-%d").to_string(),
            "$lt": (end + Duration::days(1)).format("%Y-%m-%d").to_string(),
        },
    }));
    let docs = db::find(
        &st.db,
        "interactions",
        DbQuery::new(filter)
            .project(as_doc(json!({ "agent_id": 1, "agent_name": 1, "overall_score": 1, "auto_failed": 1, "created_at": 1 })))
            .limit(bq::MAX_AUDITS as i64 + 1),
    )
    .await?;
    let truncated = docs.len() > bq::MAX_AUDITS;
    let audits: Vec<Audit> = docs
        .iter()
        .take(bq::MAX_AUDITS)
        .filter(|d| parse_iso(&doc_str(d, "created_at")).is_some_and(|t| t >= start && t < end))
        .map(|d| Audit {
            agent_id: doc_str(d, "agent_id"),
            agent_name: doc_str(d, "agent_name"),
            score: doc_f64(d, "overall_score"),
            fatal: doc_bool(d, "auto_failed"),
        })
        .collect();
    let unlinked = audits
        .iter()
        .filter(|a| a.agent_id.trim().is_empty())
        .count();
    debug_assert!(audits.len() <= bq::MAX_AUDITS);
    Ok((audits, unlinked, truncated))
}

/// The month's ranking worked out from today's data.
async fn live_report(st: &AppState, form: &Document, month: &str) -> ApiResult<Document> {
    let bounds = check_month(month)?;
    let (audits, unlinked, truncated) = load_audits(st, form, bounds).await?;
    let ranking = bq::rank(bq::summarize(&audits), bq::MIN_AUDITS);
    let ranking = serde_json::to_value(&ranking)
        .map_err(|e| AppError::internal(format!("could not build report: {e}")))?;
    let mut report = as_doc(json!({
        "form_id": form_key(form),
        "form_name": doc_str(form, "name"),
        "month": month,
        "min_audits": bq::MIN_AUDITS,
        "min_agents": bq::MIN_AGENTS,
        "audits": audits.len(),
        "unlinked_audits": unlinked,
        "truncated": truncated,
    }));
    report.extend(Document::from_value(ranking));
    debug_assert!(report.contains_key("agents"));
    debug_assert!(unlinked <= audits.len());
    Ok(report)
}

fn snapshot_id(form: &Document, month: &str) -> String {
    let id = format!("bq-{}-{}", form_key(form), month);
    debug_assert!(id.len() > 10);
    debug_assert!(id.ends_with(month));
    id
}

/// The frozen snapshot of the month when there is one, otherwise the live ranking.
async fn report_for(st: &AppState, form: &Document, month: &str) -> ApiResult<Document> {
    let stored = db::find_one(
        &st.db,
        "bq_snapshots",
        as_doc(json!({ "id": snapshot_id(form, month) })),
    )
    .await?;
    let mut report = match stored {
        Some(snapshot) => snapshot,
        None => live_report(st, form, month).await?,
    };
    let frozen = report.contains_key("taken_at");
    report.insert("frozen".to_string(), Value::Bool(frozen));
    let complete = month < bq::current_month(Utc::now()).as_str();
    report.insert("complete_month".to_string(), Value::Bool(complete));
    debug_assert!(report.contains_key("agents"));
    debug_assert!(!frozen || report.contains_key("id"));
    Ok(report)
}

/// Agents a team lead may see, or `None` for roles that see everyone.
async fn visible_agents(st: &AppState, member: &Document) -> ApiResult<Option<HashSet<String>>> {
    if role_of(member) != "team_lead" {
        return Ok(None);
    }
    let me = doc_str(member, "user_id");
    debug_assert!(!me.is_empty());
    let team = db::find(
        &st.db,
        "users",
        DbQuery::new(as_doc(json!({ "team_lead_id": &me })))
            .project(as_doc(json!({ "user_id": 1 })))
            .limit(MAX_TEAM),
    )
    .await?;
    let ids: HashSet<String> = team.iter().map(|u| doc_str(u, "user_id")).collect();
    debug_assert!(!ids.contains(&me));
    Ok(Some(ids))
}

/// Whether each agent was in BQ the month before, when that month could be ranked.
fn last_month_flags(previous: &Document) -> HashMap<String, bool> {
    let mut flags = HashMap::new();
    if !doc_bool(previous, "enough_agents") {
        return flags;
    }
    let agents = previous.get("agents").and_then(Value::as_array);
    for a in agents.into_iter().flatten().filter_map(Value::as_object) {
        if a.get("rank").is_some_and(|r| !r.is_null()) {
            flags.insert(doc_str(a, "agent_id"), doc_bool(a, "bq"));
        }
    }
    debug_assert!(flags.len() <= agents.map_or(0, Vec::len));
    debug_assert!(flags.keys().all(|k| !k.is_empty()));
    flags
}

/// Keep the agents this member may see and mark who was in BQ last month too.
fn scope_agents(
    report: &mut Document,
    team: Option<&HashSet<String>>,
    last_month: &HashMap<String, bool>,
) {
    let agents = report
        .get("agents")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let total = agents.len();
    let kept: Vec<Value> = agents
        .into_iter()
        .filter_map(|v| match v {
            Value::Object(mut a) => {
                let id = doc_str(&a, "agent_id");
                if team.is_some_and(|t| !t.contains(&id)) {
                    return None;
                }
                let flag = last_month.get(&id).map_or(Value::Null, |b| Value::Bool(*b));
                a.insert("bq_last_month".to_string(), flag);
                Some(Value::Object(a))
            }
            _ => None,
        })
        .collect();
    debug_assert!(kept.len() <= total);
    report.insert(
        "scope".to_string(),
        json!(if team.is_some() { "team" } else { "all" }),
    );
    report.insert("agents".to_string(), Value::Array(kept));
    debug_assert!(report.contains_key("scope"));
}

async fn get_report(
    State(st): State<AppState>,
    Member(m): Member,
    Query(q): Query<MonthIn>,
) -> ApiResult<Json<Document>> {
    ensure_role(&m, &VIEW_ROLES)?;
    let month = q.month.trim().to_string();
    check_month(&month)?;
    let form = find_form(&st, &q.form_id).await?;
    let mut report = report_for(&st, &form, &month).await?;
    let previous = match bq::previous_month(&month) {
        Some(prev) => report_for(&st, &form, &prev).await?,
        None => Document::new(),
    };
    let team = visible_agents(&st, &m).await?;
    scope_agents(&mut report, team.as_ref(), &last_month_flags(&previous));
    debug_assert!(report.contains_key("frozen"));
    debug_assert!(team.is_none() || report.get("scope") == Some(&json!("team")));
    Ok(Json(report))
}

/// Freeze a finished month. Returns `None` when it was frozen already.
async fn take_snapshot(
    st: &AppState,
    form: &Document,
    month: &str,
    by: (&str, &str),
    trigger: &str,
) -> ApiResult<Option<Document>> {
    debug_assert!(!trigger.is_empty());
    let id = snapshot_id(form, month);
    if db::find_one(&st.db, "bq_snapshots", as_doc(json!({ "id": &id })))
        .await?
        .is_some()
    {
        return Ok(None);
    }
    let mut snapshot = live_report(st, form, month).await?;
    snapshot.extend(as_doc(json!({
        "id": &id,
        "taken_at": now(),
        "taken_by": by.0,
        "taken_by_name": by.1,
        "trigger": trigger,
    })));
    db::insert(&st.db, "bq_snapshots", snapshot.clone()).await?;
    debug_assert!(snapshot.contains_key("taken_at"));
    Ok(Some(snapshot))
}

async fn create_snapshot(
    State(st): State<AppState>,
    Member(m): Member,
    Json(body): Json<MonthIn>,
) -> ApiResult<Json<Document>> {
    ensure_role(&m, &MANAGE_ROLES)?;
    let month = body.month.trim().to_string();
    check_month(&month)?;
    if month.as_str() >= bq::current_month(Utc::now()).as_str() {
        return Err(AppError::bad("Only a finished month can be frozen"));
    }
    let form = find_form(&st, &body.form_id).await?;
    let by = (doc_str(&m, "user_id"), doc_str(&m, "name"));
    let snapshot = take_snapshot(&st, &form, &month, (&by.0, &by.1), "manual")
        .await?
        .ok_or_else(|| AppError::conflict("This month is already frozen"))?;
    debug_assert_eq!(doc_str(&snapshot, "month"), month);
    debug_assert!(snapshot.contains_key("id"));
    Ok(Json(snapshot))
}

async fn list_snapshots(
    State(st): State<AppState>,
    Member(m): Member,
    Query(q): Query<SnapshotsQuery>,
) -> ApiResult<Json<Vec<Document>>> {
    ensure_role(&m, &VIEW_ROLES)?;
    let mut filter = Document::new();
    if let Some(form_id) = q.form_id.filter(|f| !f.trim().is_empty()) {
        filter.insert(
            "form_id".to_string(),
            Value::String(form_id.trim().to_string()),
        );
    }
    let fields = json!({ "id": 1, "form_id": 1, "form_name": 1, "month": 1, "ranked": 1, "bq_count": 1, "cutoff": 1, "taken_at": 1, "taken_by_name": 1, "trigger": 1 });
    let rows = db::find(
        &st.db,
        "bq_snapshots",
        DbQuery::new(filter)
            .project(as_doc(fields))
            .sort(as_doc(json!({ "month": -1 })))
            .limit(MAX_SNAPSHOTS),
    )
    .await?;
    debug_assert!(rows.len() <= MAX_SNAPSHOTS as usize);
    debug_assert!(rows.iter().all(|r| !r.contains_key("agents")));
    Ok(Json(rows))
}

fn cron_authorized(st: &AppState, headers: &HeaderMap) -> bool {
    let secret = &st.cfg.webhook_cron_secret;
    let given = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    // Compare digests so the comparison time does not depend on how much of the secret matches.
    let ok = !secret.is_empty() && sha256_hex(given) == sha256_hex(secret);
    debug_assert!(!ok || !given.is_empty());
    debug_assert!(!ok || !secret.is_empty());
    ok
}

/// Scheduled job: freeze last month for every process. Safe to run more than once.
async fn cron_snapshot(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    if !cron_authorized(&st, &headers) {
        return Err(AppError::unauthorized("Unauthorized"));
    }
    let month = bq::previous_month(&bq::current_month(Utc::now()))
        .ok_or_else(|| AppError::internal("could not work out last month"))?;
    let forms = db::find(
        &st.db,
        "qa_forms",
        DbQuery::new(Document::new()).limit(MAX_FORMS),
    )
    .await?;
    let (mut taken, mut skipped) = (0usize, 0usize);
    for form in forms.iter().filter(|f| !form_key(f).is_empty()) {
        match take_snapshot(&st, form, &month, ("cron", "Scheduled job"), "cron").await? {
            Some(_) => taken += 1,
            None => skipped += 1,
        }
    }
    debug_assert!(taken + skipped <= forms.len());
    debug_assert_eq!(month.len(), 7);
    Ok(Json(
        json!({ "month": month, "frozen": taken, "already_frozen": skipped }),
    ))
}
