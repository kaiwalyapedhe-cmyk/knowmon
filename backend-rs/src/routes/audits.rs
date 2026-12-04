//! Audit Form submissions: create/update, attachments, and the link to interactions and coaching.

use super::transmon::{non_empty_or, parse_transmon_row, pick_non_empty};
use crate::audit_score::{self, AuditScore, COACHING_THRESHOLD};
use crate::auth::{role_of, Qa, Staff};
use crate::db;
use crate::error::{ApiResult, AppError};
use crate::state::AppState;
use crate::storage;
use crate::util::*;
use axum::body::Body;
use axum::extract::{Multipart, Path, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Map, Value};

const MAX_ATTACHMENT_BYTES: usize = 25 * 1024 * 1024;
const MAX_UPLOAD_FIELDS: usize = 8;
const MAX_EXTENSION_LEN: usize = 8;
/// Form Id used by the audit form when no QA form is configured.
const GENERIC_FORM: &str = "GENERIC_FORM";

/// Fields the server owns. Copies sent by the browser (or custom form fields that happen to
/// have the same name) are dropped; custom values are still kept under `section_b`.
const SERVER_FIELDS: [&str; 20] = [
    "id",
    "audit_id",
    "Audit Id",
    "Audit Score",
    "audit_score",
    "Scorable Value",
    "Scoring Value",
    "Fatal Count",
    "fatal_count",
    "Fatal Status",
    "fatal_status",
    "Created By",
    "created_by_id",
    "created_at",
    "updated_at",
    "imported_at",
    "domain_scores",
    "form_id",
    "agent_id",
    "agent_name",
];

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/qa-ops/transmon/audits", post(create_audit))
        .route("/qa-ops/audits", post(create_audit))
        .route(
            "/qa-ops/transmon/audits/:audit_id",
            axum::routing::put(update_audit),
        )
        .route("/qa-ops/audits/:audit_id", axum::routing::put(update_audit))
        .route("/qa-ops/audits/attachments", post(upload_attachment))
        .route(
            "/qa-ops/audits/attachments/:file_id",
            get(download_attachment),
        )
}

// ---------- building the audit record ----------

async fn find_form(st: &AppState, form_id: &str) -> ApiResult<Document> {
    if form_id.is_empty() {
        return Err(AppError::bad("Choose a QA form"));
    }
    let by_id = as_doc(json!({ "$or": [{ "id": form_id }, { "form_id": form_id }] }));
    debug_assert_eq!(by_id.len(), 1);
    match db::find_one(&st.db, "qa_forms", by_id).await? {
        Some(form) => Ok(form),
        None if form_id == GENERIC_FORM => Ok(Document::new()),
        None => Err(AppError::bad("This QA form no longer exists")),
    }
}

fn apply_score(doc: &mut Document, result: &AuditScore) {
    debug_assert!(result.score.is_finite());
    debug_assert!(result.fatal_count >= 0);
    let fatal_status = if result.fatal { "Yes" } else { "No" };
    doc.insert("Audit Score", result.score.to_string());
    doc.insert("Scorable Value", result.scorable.to_string());
    doc.insert("Scoring Value", result.scoring.to_string());
    doc.insert("Fatal Count", result.fatal_count.to_string());
    doc.insert("Fatal Status", fatal_status);
    doc.insert("audit_score", json!(result.score));
    doc.insert("fatal_count", json!(result.fatal_count));
    doc.insert("fatal_status", fatal_status);
    doc.insert("domain_scores", result.domains.clone());
}

/// Turn a submitted form into an audit record, scored from the form definition.
async fn build_audit(
    st: &AppState,
    mut raw: Map<String, Value>,
    audit_id: Option<&str>,
    created_by: &str,
) -> ApiResult<(Document, AuditScore)> {
    debug_assert!(audit_id.is_none_or(|id| !id.is_empty()));
    let section_b = raw.remove("section_b").filter(Value::is_object);
    let answers = raw
        .remove("section_answers")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    for key in SERVER_FIELDS {
        raw.remove(key);
    }
    let form_id = non_empty_or(&raw, &["Form Id"], String::new());
    let form = find_form(st, &form_id).await?;
    let ztp = pick_non_empty(&raw, &["Ztp", "ztp"]).eq_ignore_ascii_case("yes");
    let result = audit_score::score(&audit_score::questions_of(&form), &answers, ztp)?;

    let id = audit_id.map_or_else(
        || {
            let short: String = new_id().chars().take(8).collect();
            format!("{form_id}-{short}")
        },
        str::to_string,
    );
    raw.insert("Audit Id".into(), json!(id));
    raw.insert("Created By".into(), json!(created_by));
    let mut doc = parse_transmon_row(raw);
    doc.insert("section_answers", answers);
    if let Some(values) = section_b {
        doc.insert("section_b", values);
    }
    apply_score(&mut doc, &result);
    debug_assert_eq!(doc_str(&doc, "id"), id);
    Ok((doc, result))
}

// ---------- interaction + coaching ----------

/// The account behind the "Agent ID" typed or picked in the form (an email, login or id).
/// Agents only see records carrying their `user_id`; unknown agents stay unlinked.
async fn agent_account(st: &AppState, agent: &str) -> ApiResult<String> {
    let key = agent.trim();
    if key.is_empty() {
        return Ok(String::new());
    }
    let lower = key.to_lowercase();
    debug_assert!(!lower.is_empty());
    let mut filter = in_env(st.env_name());
    filter.insert(
        "$or",
        json!([{ "user_id": key }, { "email": &lower }, { "username": &lower }]),
    );
    debug_assert_eq!(filter.len(), 2);
    let user = db::find_one(&st.db, "users", filter).await?;
    Ok(user.map(|u| doc_str(&u, "user_id")).unwrap_or_default())
}

fn display_agent(doc: &Document) -> String {
    let name = doc_str(doc, "Agentname");
    debug_assert!(doc.contains_key("id"));
    debug_assert_eq!(name.trim(), name, "normalised by parse_transmon_row");
    if name.is_empty() {
        doc_str(doc, "Agentid")
    } else {
        name
    }
}

async fn sync_interaction(
    st: &AppState,
    doc: &Document,
    result: &AuditScore,
    agent_id: &str,
    actor: &Document,
) -> ApiResult<()> {
    let audit_id = doc_str(doc, "id");
    debug_assert!(!audit_id.is_empty());
    debug_assert!(result.scored);
    let set = as_doc(json!({
        "source": "audit_form",
        "agent_id": agent_id,
        "agent_name": display_agent(doc),
        "form_id": doc_str(doc, "Form Id"),
        "form_name": doc_str(doc, "process_name"),
        "process_name": doc_str(doc, "process_name"),
        "client_name": doc_str(doc, "client_name"),
        "channel": "all",
        "score": result.score,
        "overall_score": result.score,
        "fatal": result.fatal,
        "fatal_count": result.fatal_count,
        "auto_failed": result.fatal,
        "criteria_results": &result.results,
        "status": "scored",
        "evaluated_by": doc_str(actor, "name"),
        "updated_at": now(),
    }));
    let on_insert = as_doc(json!({
        "compliance_flags": [],
        "strengths": [],
        "improvements": [],
        "recommended_article_ids": [],
        "summary": doc_str(doc, "Observations"),
        "created_by": doc_str(actor, "user_id"),
        "created_at": now(),
    }));
    let by_id = as_doc(json!({ "id": &audit_id }));
    db::upsert_set(&st.db, "interactions", by_id, set, on_insert).await?;
    Ok(())
}

fn coaching_session(doc: &Document, result: &AuditScore, actor: &Document) -> Document {
    let audit_id = doc_str(doc, "id");
    debug_assert!(!audit_id.is_empty());
    debug_assert!(result.fatal || result.score < COACHING_THRESHOLD);
    let focus = if result.fatal {
        "Fatal / ZTP compliance breach".to_string()
    } else {
        format!("Audit score below {COACHING_THRESHOLD}%")
    };
    let missed: Vec<Value> = result
        .results
        .iter()
        .filter(|r| r.get("passed") == Some(&Value::Bool(false)))
        .filter_map(|r| r.get("name").and_then(Value::as_str))
        .take(10)
        .map(|name| json!({ "text": format!("Review: {name}"), "done": false }))
        .collect();
    as_doc(json!({
        "interaction_id": &audit_id,
        "form_id": doc_str(doc, "Form Id"),
        "process_name": doc_str(doc, "process_name"),
        "focus": focus,
        "notes": format!("Assigned automatically from audit {audit_id} (score {}%).", result.score),
        "scheduled_for": "",
        "status": "scheduled",
        "action_items": missed,
        "article_ids": [],
        "course_ids": [],
        "coach_id": doc_str(actor, "user_id"),
        "coach_name": doc_str(actor, "name"),
        "created_by": doc_str(actor, "user_id"),
        "created_at": now(),
    }))
}

async fn sync_coaching(
    st: &AppState,
    doc: &Document,
    result: &AuditScore,
    agent_id: &str,
    actor: &Document,
) -> ApiResult<()> {
    let by_id = as_doc(json!({ "id": format!("coach-{}", doc_str(doc, "id")) }));
    debug_assert_eq!(by_id.len(), 1);
    debug_assert!(result.scored);
    // An existing session follows corrections to the audit, but keeps the coach's own edits.
    let set = as_doc(json!({
        "agent_id": agent_id,
        "agent_name": display_agent(doc),
        "score": result.score,
    }));
    if result.fatal || result.score < COACHING_THRESHOLD {
        let session = coaching_session(doc, result, actor);
        db::upsert_set(&st.db, "coaching", by_id, set, session).await?;
    } else {
        db::set_fields(&st.db, "coaching", by_id, set).await?;
    }
    Ok(())
}

async fn sync_audit(
    st: &AppState,
    doc: &Document,
    result: &AuditScore,
    actor: &Document,
) -> ApiResult<()> {
    debug_assert!(!doc_str(doc, "id").is_empty());
    debug_assert!(!doc_str(actor, "user_id").is_empty());
    if !result.scored {
        return Ok(());
    }
    let agent_id = agent_account(st, &doc_str(doc, "Agentid")).await?;
    sync_interaction(st, doc, result, &agent_id, actor).await?;
    sync_coaching(st, doc, result, &agent_id, actor).await
}

// ---------- handlers ----------

async fn create_audit(
    State(st): State<AppState>,
    Qa(m): Qa,
    Json(raw): Json<Map<String, Value>>,
) -> ApiResult<Json<Document>> {
    let (mut doc, result) = build_audit(&st, raw, None, &doc_str(&m, "name")).await?;
    debug_assert!(doc.contains_key("id"));
    debug_assert!(doc.contains_key("audit_score"));
    doc.insert("created_by_id", doc_str(&m, "user_id"));
    doc.insert("created_at", now());
    doc.insert("updated_at", now());
    db::insert(&st.db, "transmon_audits", doc.clone()).await?;
    sync_audit(&st, &doc, &result, &m).await?;
    Ok(Json(doc))
}

fn ensure_can_edit(m: &Document, existing: &Document) -> ApiResult<()> {
    debug_assert!(existing.contains_key("id"));
    let uid = doc_str(m, "user_id");
    debug_assert!(!uid.is_empty());
    let owner_id = doc_str(existing, "created_by_id");
    // Imported audits only carry the auditor's name.
    let owns = if owner_id.is_empty() {
        doc_str(existing, "Created By") == doc_str(m, "name")
    } else {
        owner_id == uid
    };
    if role_of(m) == "qa_auditor" && !owns {
        return Err(AppError::forbidden(
            "QA Auditors can only edit their own submitted audits",
        ));
    }
    Ok(())
}

async fn log_score_change(
    st: &AppState,
    m: &Document,
    audit_id: &str,
    previous: f64,
    current: f64,
) -> ApiResult<()> {
    debug_assert!(!audit_id.is_empty());
    debug_assert!(current.is_finite());
    let entry = as_doc(json!({
        "id": new_id(),
        "interaction_id": audit_id,
        "audit_id": audit_id,
        "previous_score": previous,
        "new_score": current,
        "changed_by": doc_str(m, "user_id"),
        "changed_by_name": doc_str(m, "name"),
        "reason": "Audit Form Update",
        "created_at": now(),
    }));
    db::insert(&st.db, "score_audit", entry).await
}

async fn update_audit(
    State(st): State<AppState>,
    Qa(m): Qa,
    Path(audit_id): Path<String>,
    Json(raw): Json<Map<String, Value>>,
) -> ApiResult<Json<Document>> {
    let by_any_id = as_doc(json!({ "$or": [{ "Audit Id": &audit_id }, { "id": &audit_id }] }));
    let existing = db::find_one(&st.db, "transmon_audits", by_any_id)
        .await?
        .ok_or_else(|| AppError::not_found("Audit record not found"))?;
    ensure_can_edit(&m, &existing)?;
    let key = doc_str(&existing, "id");
    let author = doc_str(&existing, "Created By");
    let (mut doc, result) = build_audit(&st, raw, Some(&key), &author).await?;
    debug_assert_eq!(doc_str(&doc, "id"), key);
    doc.remove("imported_at");
    doc.insert("updated_at", now());
    let by_id = as_doc(json!({ "id": &key }));
    db::set_fields(&st.db, "transmon_audits", by_id.clone(), doc.clone()).await?;
    log_score_change(
        &st,
        &m,
        &key,
        doc_f64(&existing, "audit_score"),
        result.score,
    )
    .await?;
    sync_audit(&st, &doc, &result, &m).await?;
    debug_assert!(!doc.contains_key("imported_at"));
    Ok(Json(
        db::get_or_404(&st.db, "transmon_audits", by_id).await?,
    ))
}

// ---------- attachments ----------

/// `.pdf`, `.png`, … or nothing when the name has no usable extension.
fn safe_extension(filename: &str) -> String {
    let ext = filename
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= MAX_EXTENSION_LEN)
        .filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    debug_assert!(ext.len() <= MAX_EXTENSION_LEN + 1);
    debug_assert!(ext.is_empty() || ext.starts_with('.'));
    ext
}

/// Attachment ids are a UUID plus extension, so they can never point at another folder.
fn valid_file_id(file_id: &str) -> bool {
    let (stem, ext) = file_id.split_once('.').unwrap_or((file_id, ""));
    debug_assert!(stem.len() <= file_id.len());
    stem.len() == 36
        && uuid::Uuid::parse_str(stem).is_ok()
        && ext.len() <= MAX_EXTENSION_LEN
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
}

async fn read_upload(multipart: &mut Multipart) -> ApiResult<(String, Vec<u8>)> {
    for _ in 0..MAX_UPLOAD_FIELDS {
        let Some(field) = multipart
            .next_field()
            .await
            .map_err(|_| AppError::bad("Invalid upload"))?
        else {
            break;
        };
        if field.name() != Some("file") {
            continue;
        }
        let name = field.file_name().unwrap_or("attachment").to_string();
        let data = field
            .bytes()
            .await
            .map_err(|_| AppError::bad("Failed to read file"))?;
        if data.is_empty() {
            return Err(AppError::bad("The file is empty"));
        }
        if data.len() > MAX_ATTACHMENT_BYTES {
            return Err(AppError::bad("Attachments must be under 25 MB"));
        }
        debug_assert!(!data.is_empty());
        return Ok((name, data.to_vec()));
    }
    Err(AppError::bad("No file uploaded"))
}

async fn upload_attachment(
    State(st): State<AppState>,
    Qa(_m): Qa,
    mut multipart: Multipart,
) -> ApiResult<Json<Value>> {
    let (name, data) = read_upload(&mut multipart).await?;
    let file_id = format!("{}{}", new_id(), safe_extension(&name));
    debug_assert!(valid_file_id(&file_id));
    let size = data.len();
    debug_assert!(size <= MAX_ATTACHMENT_BYTES);
    storage::put_object(
        &st,
        &format!("attachments/{file_id}"),
        data,
        "application/octet-stream",
    )
    .await?;
    Ok(Json(
        json!({ "file_id": file_id, "name": name, "size": size }),
    ))
}

/// Always served as an opaque download: attachments are untrusted and must not render
/// inside the application's origin.
async fn download_attachment(
    State(st): State<AppState>,
    Staff(_m): Staff,
    Path(file_id): Path<String>,
) -> ApiResult<Response> {
    if !valid_file_id(&file_id) {
        return Err(AppError::not_found("File not found"));
    }
    let key = format!("{}/attachments/{file_id}", st.cfg.app_name);
    debug_assert!(!key.contains(".."));
    let (data, _) = storage::get_object(&st, &key).await?;
    debug_assert!(data.len() <= MAX_ATTACHMENT_BYTES);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{file_id}\""),
        )
        .body(Body::from(data))
        .map_err(|_| AppError::internal("Response build failed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachment_ids_cannot_escape_their_folder() {
        let id = new_id();
        assert!(valid_file_id(&id) && valid_file_id(&format!("{id}.pdf")));
        for bad in ["", "..", "recordings/x.wav", "a.pdf", "../../x"] {
            assert!(!valid_file_id(bad), "{bad}");
        }
        assert!(!valid_file_id(&format!("{id}.p/f")));
        assert!(!valid_file_id(&format!("{id}.tar.gz")));
        assert_eq!(safe_extension("Report.PDF"), ".pdf");
        assert_eq!(safe_extension("x.p/../f"), "");
        assert_eq!(safe_extension("noext"), "");
    }

    #[test]
    fn auditors_edit_only_their_own_audits() {
        let auditor = as_doc(json!({ "user_id": "u1", "name": "Sam", "role": "qa_auditor" }));
        let manager = as_doc(json!({ "user_id": "u2", "name": "Lee", "role": "qa_manager" }));
        let namesake = as_doc(json!({ "id": "a", "created_by_id": "u9", "Created By": "Sam" }));
        let imported = as_doc(json!({ "id": "b", "Created By": "Sam" }));
        assert!(ensure_can_edit(&auditor, &namesake).is_err());
        assert!(ensure_can_edit(&auditor, &imported).is_ok());
        assert!(ensure_can_edit(&manager, &namesake).is_ok());
    }
}
