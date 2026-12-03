//! Transmon / CadenceCX QA Operations — Audit Reports, Import/Export, and Auto-Sampling.

use crate::auth::{role_of, Qa, Staff};
use crate::db::{self, Query as DbQuery};
use crate::error::{ApiResult, AppError};
use crate::state::AppState;
use crate::util::*;
use axum::body::Body;
use axum::extract::{Multipart, Path, Query as QueryParams, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use calamine::{open_workbook_auto_from_rs, Data, Reader};
use rand::seq::SliceRandom;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::io::Cursor;

const MAX_IMPORT_BYTES: usize = 25 * 1024 * 1024;
const MAX_IMPORT_ROWS: usize = 10_000;
const MAX_EXPORT_ROWS: i64 = 10_000;
const MAX_PAGE_SIZE: i64 = 200;

const TRANSMON_COLUMNS: [&str; 74] = [
    "Audit Id",
    "Form Id",
    "Audit Score",
    "Scorable Value",
    "Scoring Value",
    "Emp Code",
    "CadenceCX Id",
    "Agentid",
    "Agentname",
    "Escalation Date",
    "Escalation Time",
    "City Name",
    "Order Id",
    "Ews Flagged On Onesupport",
    "Customer Karma",
    "Scope",
    "Issue Category",
    "Issue Sub Category",
    "Issue Sub Sub Category",
    "Acpt",
    "L1 Reason",
    "L2 Reason",
    "Reason Categorisation",
    "Agent Opportunity",
    "Cpt Opportunity",
    "Observations",
    "Konnect Id",
    "Chat Ticket Id",
    "Escalation Type",
    "Rca Level",
    "Ldap Id",
    "Ldap Name",
    "Ldap Email Id",
    "Ldap Location",
    "Ztp",
    "Queue",
    "NA1",
    "Q1-Reason",
    "Q1-Remarks",
    "NA2",
    "Q2-Reason",
    "Q2-Remarks",
    "NA3",
    "Q3-Reason",
    "Q3-Remarks",
    "Fatal Count",
    "Fatal Status",
    "Agent Comments",
    "Agent Disposition",
    "Teamleader",
    "Sample To",
    "Created By",
    "Agent Disposition Date",
    "Agent Disposition Time",
    "Audit Start Date",
    "Audit Started Time",
    "Createdon Date",
    "Createdon Time",
    "Rebuttal Comments",
    "Rebuttal Reasons",
    "Disagree",
    "Rebuttal Raised Date",
    "Rebuttal Closed Date",
    "File Id",
    "Tl Disposition By",
    "Tl Disposition On",
    "Rebuttal Status",
    "Na",
    "Tenurity",
    "Joining Week",
    "Joining Month",
    "Audit Evaluation Duration",
    "Voice FeedBack Status",
    "File Upload Status",
];

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/qa-ops/transmon/metadata", get(get_metadata))
        .route("/qa-ops/audits/metadata", get(get_metadata))
        .route(
            "/qa-ops/transmon/audits",
            get(list_audits).post(create_audit),
        )
        .route("/qa-ops/audits", get(list_audits).post(create_audit))
        .route(
            "/qa-ops/transmon/audits/:audit_id",
            get(get_audit_detail).put(update_audit),
        )
        .route(
            "/qa-ops/audits/:audit_id",
            get(get_audit_detail).put(update_audit),
        )
        .route("/qa-ops/transmon/import", post(import_records))
        .route("/qa-ops/transmon/export", get(export_records))
        .route(
            "/qa-ops/transmon/generate-sampling",
            post(generate_sampling),
        )
        .route("/qa-ops/transmon/save-sampling", post(save_sampling))
        .route(
            "/qa-ops/transmon/sampling-processes",
            get(list_sampling_processes),
        )
        .route(
            "/qa-ops/transmon/sampling-processes/:process_id",
            delete(delete_sampling_process),
        )
}

fn clean_str(val: &str) -> String {
    let s = val.trim();
    if s == "None" {
        String::new()
    } else {
        s.to_string()
    }
}

fn pick_non_empty(map: &Map<String, Value>, keys: &[&str]) -> String {
    for k in keys {
        if let Some(v) = map.get(*k).and_then(|x| x.as_str()) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

fn normalize_raw_map(raw: Map<String, Value>) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in raw {
        let key = k.trim().to_string();
        if key.is_empty() {
            continue;
        }
        let s = match v {
            Value::String(s) => clean_str(&s),
            Value::Null => String::new(),
            other => clean_str(&other.to_string()),
        };
        m.insert(key, Value::String(s));
    }
    m
}

fn non_empty_or(map: &Map<String, Value>, keys: &[&str], fallback: String) -> String {
    let v = pick_non_empty(map, keys);
    if v.is_empty() {
        fallback
    } else {
        v
    }
}

pub fn parse_transmon_row(raw: Map<String, Value>) -> Document {
    let mut m = normalize_raw_map(raw);
    let audit_id = non_empty_or(&m, &["Audit Id", "audit_id"], new_id());
    let form_id = non_empty_or(&m, &["Form Id", "form_id"], "SM FORM".into());
    let default_proc = if form_id.contains("0053") {
        "SM FORM".into()
    } else {
        form_id.clone()
    };
    let process_name = non_empty_or(&m, &["process_name"], default_proc);
    let cadence_id = pick_non_empty(&m, &["CadenceCX Id", "Transmon Id", "cadencecx_id"]);
    let audit_score: f64 = pick_non_empty(&m, &["Audit Score", "audit_score"])
        .parse()
        .unwrap_or(0.0);
    let fatal_count: i64 = pick_non_empty(&m, &["Fatal Count", "fatal_count"])
        .parse::<f64>()
        .map(|f| f as i64)
        .unwrap_or(0);
    let fatal_status = non_empty_or(
        &m,
        &["Fatal Status"],
        if fatal_count > 0 {
            "Yes".into()
        } else {
            "No".into()
        },
    );
    let ztp = non_empty_or(&m, &["Ztp", "ztp"], "No".into());

    for (dst, srcs) in [
        ("agent_name", ["Agentname", "agent_name"].as_slice()),
        ("agent_id", ["Agentid", "agent_id"].as_slice()),
        ("order_id", ["Order Id", "order_id"].as_slice()),
        ("city_name", ["City Name", "city_name"].as_slice()),
        (
            "escalation_date",
            ["Escalation Date", "escalation_date"].as_slice(),
        ),
        (
            "created_date",
            ["Createdon Date", "created_date"].as_slice(),
        ),
    ] {
        m.insert(dst.into(), Value::String(pick_non_empty(&m, srcs)));
    }
    m.insert("id".into(), Value::String(audit_id.clone()));
    m.insert("audit_id".into(), Value::String(audit_id));
    m.insert("form_id".into(), Value::String(form_id));
    m.insert("process_name".into(), Value::String(process_name));
    m.insert("CadenceCX Id".into(), Value::String(cadence_id.clone()));
    m.insert("Transmon Id".into(), Value::String(cadence_id.clone()));
    m.insert("cadencecx_id".into(), Value::String(cadence_id));
    m.insert("audit_score".into(), json!(audit_score));
    m.insert("fatal_count".into(), json!(fatal_count));
    m.insert("fatal_status".into(), Value::String(fatal_status));
    m.insert("ztp".into(), Value::String(ztp));
    m.entry("imported_at")
        .or_insert_with(|| Value::String(now()));
    Document(m)
}

async fn collect_evaluators(st: &AppState) -> ApiResult<Vec<Value>> {
    let users = db::find(
        &st.db,
        "users",
        DbQuery::new(in_env(st.env_name())).limit(200),
    )
    .await?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut evaluators: Vec<Value> = Vec::new();
    for u in users.into_iter().filter(|u| !doc_bool(u, "disabled")) {
        let email = doc_str(&u, "email");
        let name = doc_str(&u, "name");
        let val = if email.is_empty() {
            name.clone()
        } else {
            email
        };
        if !val.is_empty() && seen.insert(val.clone()) {
            let label = if name.is_empty() {
                val.clone()
            } else {
                format!("{name} ({val})")
            };
            evaluators.push(json!({ "value": val, "label": label }));
        }
    }
    let sample_tos = db::distinct(&st.db, "transmon_audits", "Sample To", Document::new()).await?;
    let created_bys =
        db::distinct(&st.db, "transmon_audits", "Created By", Document::new()).await?;
    for v in sample_tos.into_iter().chain(created_bys) {
        if let Some(s) = v
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "-")
        {
            if seen.insert(s.to_string()) {
                evaluators.push(json!({ "value": s, "label": s }));
            }
        }
    }
    Ok(evaluators)
}

async fn get_metadata(State(st): State<AppState>, Staff(_m): Staff) -> ApiResult<Json<Value>> {
    let forms = db::distinct(&st.db, "transmon_audits", "Form Id", Document::new()).await?;
    let procs = db::distinct(&st.db, "transmon_audits", "process_name", Document::new()).await?;
    let qa_forms = db::find(&st.db, "qa_forms", DbQuery::new(Document::new()).limit(500)).await?;
    let mut proc_set: HashSet<String> = HashSet::from(["SM FORM".to_string()]);
    for v in forms.into_iter().chain(procs) {
        if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            proc_set.insert(s.to_string());
        }
    }
    for f in &qa_forms {
        let pname = doc_str(f, "process_name");
        let fname = doc_str(f, "name");
        if !pname.is_empty() {
            proc_set.insert(pname);
        } else if !fname.is_empty() {
            proc_set.insert(fname);
        }
    }
    let mut all_processes: Vec<String> = proc_set.into_iter().collect();
    all_processes.sort();
    let evaluators = collect_evaluators(&st).await?;

    Ok(Json(json!({
        "processes": all_processes,
        "forms": qa_forms,
        "evaluators": evaluators,
        "years": ["2026", "2025", "2024"],
        "months": ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
        "weeks": ["Week 1", "Week 2", "Week 3", "Week 4", "Week 5"],
        "audit_types": ["Normal", "Targeted", "High Value Orders", "Fatal Re-audit"]
    })))
}

#[derive(Deserialize)]
struct AuditListQuery {
    #[serde(default)]
    process_name: String,
    #[serde(default)]
    search_field: String,
    #[serde(default)]
    search_query: String,
    #[serde(default = "default_calc")]
    calc_type: String,
    #[serde(default = "default_page")]
    page: i64,
    #[serde(default = "default_page_size")]
    page_size: i64,
}

fn default_calc() -> String {
    "New".into()
}
fn default_page() -> i64 {
    1
}
fn default_page_size() -> i64 {
    10
}

fn build_audit_filter(process_name: &str, search_field: &str, search_query: &str) -> Document {
    let mut clauses: Vec<Value> = Vec::new();
    let proc = process_name.trim();
    if !proc.is_empty() && proc != "All" {
        clauses.push(json!({
            "$or": [
                { "Form Id": { "$regex": proc, "$options": "i" } },
                { "process_name": { "$regex": proc, "$options": "i" } }
            ]
        }));
    }
    let sq = search_query.trim();
    if !sq.is_empty() {
        let fields: Vec<&str> = match search_field {
            "id" => vec!["Audit Id", "id"],
            "Audit Id" => vec!["Audit Id"],
            "CadenceCX Id" | "Transmon Id" => vec!["CadenceCX Id", "Transmon Id"],
            "Agentid" => vec!["Agentid"],
            "Agentname" => vec!["Agentname"],
            "Order Id" => vec!["Order Id"],
            "City Name" => vec!["City Name"],
            "Issue Category" => vec!["Issue Category"],
            "Teamleader" => vec!["Teamleader"],
            "Created By" => vec!["Created By"],
            _ => vec![
                "Audit Id",
                "Agentid",
                "Agentname",
                "Order Id",
                "City Name",
                "Issue Category",
                "Teamleader",
            ],
        };
        let ors: Vec<Value> = fields
            .into_iter()
            .map(|f| json!({ f: { "$regex": sq, "$options": "i" } }))
            .collect();
        clauses.push(json!({ "$or": ors }));
    }
    if clauses.is_empty() {
        Document::new()
    } else if clauses.len() == 1 {
        Document::from_value(clauses.into_iter().next().unwrap_or_default())
    } else {
        as_doc(json!({ "$and": clauses }))
    }
}

async fn list_audits(
    State(st): State<AppState>,
    Staff(_m): Staff,
    QueryParams(q): QueryParams<AuditListQuery>,
) -> ApiResult<Json<Value>> {
    let page = q.page.max(1);
    let page_size = q.page_size.clamp(1, MAX_PAGE_SIZE);
    let flt = build_audit_filter(&q.process_name, &q.search_field, &q.search_query);

    let total = db::count(&st.db, "transmon_audits", flt.clone()).await? as i64;
    let skip = (page - 1).saturating_mul(page_size);
    let items = db::find(
        &st.db,
        "transmon_audits",
        DbQuery::new(flt.clone()).offset(skip).limit(page_size),
    )
    .await?;

    let matching = db::find(
        &st.db,
        "transmon_audits",
        DbQuery::new(flt).limit(MAX_EXPORT_ROWS),
    )
    .await?;
    let mut sum = 0.0_f64;
    let mut fatal_count = 0_i64;
    let mut ztp_count = 0_i64;
    for it in &matching {
        sum += doc_f64(it, "audit_score");
        if doc_i64(it, "fatal_count") > 0 || doc_str(it, "Fatal Status") == "Yes" {
            fatal_count += 1;
        }
        if doc_str(it, "ztp").eq_ignore_ascii_case("yes")
            || doc_str(it, "Ztp").eq_ignore_ascii_case("yes")
        {
            ztp_count += 1;
        }
    }
    let avg_score = if matching.is_empty() {
        0.0
    } else {
        round2(sum / matching.len() as f64)
    };
    let total_pages = ((total + page_size - 1) / page_size).max(1);

    Ok(Json(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
        "total_pages": total_pages,
        "calc_type": q.calc_type,
        "summary": {
            "total_records": total,
            "avg_score": avg_score,
            "fatal_count": fatal_count,
            "ztp_count": ztp_count
        }
    })))
}

async fn get_audit_detail(
    State(st): State<AppState>,
    Staff(_m): Staff,
    Path(audit_id): Path<String>,
) -> ApiResult<Json<Document>> {
    let doc = db::find_one(
        &st.db,
        "transmon_audits",
        as_doc(json!({ "$or": [{ "Audit Id": &audit_id }, { "id": &audit_id }] })),
    )
    .await?
    .ok_or_else(|| AppError::not_found("Audit record not found"))?;
    Ok(Json(doc))
}

fn build_audit_doc(
    mut raw: Map<String, Value>,
    actor_name: &str,
    existing_id: Option<&str>,
) -> Document {
    let section_answers = raw.remove("section_answers");
    let section_b = raw.remove("section_b");
    let form_id = non_empty_or(&raw, &["Form Id", "form_id"], "GENERIC".into());
    if let Some(id) = existing_id {
        raw.insert("Audit Id".into(), json!(id));
        raw.insert("id".into(), json!(id));
    } else if pick_non_empty(&raw, &["Audit Id", "audit_id"]).is_empty() {
        let short = &new_id()[..8];
        let gen_id = format!("{form_id}-{short}");
        raw.insert("Audit Id".into(), json!(gen_id));
    }
    if pick_non_empty(&raw, &["Created By"]).is_empty() && !actor_name.is_empty() {
        raw.insert("Created By".into(), json!(actor_name));
    }
    let mut doc = parse_transmon_row(raw);
    if let Some(sa) = section_answers {
        doc.insert("section_answers", sa);
    }
    if let Some(sb) = section_b {
        doc.insert("section_b", sb);
    }
    doc
}

async fn sync_audit_to_interaction_and_coaching(
    st: &AppState,
    doc: &Document,
    actor: &Document,
) -> ApiResult<()> {
    let audit_id = doc_str(doc, "id");
    let score = doc_f64(doc, "audit_score");
    let fatal_count = doc_i64(doc, "fatal_count");
    let fatal = fatal_count > 0 || doc_str(doc, "fatal_status").eq_ignore_ascii_case("yes");
    let agent_id = doc_str(doc, "Agentid");
    let agent_name = doc_str(doc, "Agentname");
    let form_id = doc_str(doc, "Form Id");
    let process_name = doc_str(doc, "process_name");
    let interaction_doc = as_doc(json!({
        "id": &audit_id,
        "source": "audit_form",
        "agent_id": &agent_id,
        "agent_name": if agent_name.is_empty() { &agent_id } else { &agent_name },
        "form_id": &form_id,
        "process_name": &process_name,
        "client_name": doc_str(doc, "client_name"),
        "channel": "all",
        "score": score,
        "overall_score": score,
        "fatal": fatal,
        "fatal_count": fatal_count,
        "status": "scored",
        "evaluated_by": doc_str(actor, "name"),
        "updated_at": now(),
    }));
    let exists = db::find_one(&st.db, "interactions", as_doc(json!({ "id": &audit_id }))).await?;
    if exists.is_some() {
        db::set_fields(
            &st.db,
            "interactions",
            as_doc(json!({ "id": &audit_id })),
            interaction_doc,
        )
        .await?;
    } else {
        let mut created = interaction_doc;
        created.insert("created_at", json!(now()));
        db::insert(&st.db, "interactions", created).await?;
    }
    if fatal || score < 70.0 {
        let coach_id = format!("coach-{audit_id}");
        let has_coach =
            db::find_one(&st.db, "coaching", as_doc(json!({ "id": &coach_id }))).await?;
        if has_coach.is_none() {
            let reason = if fatal {
                "Auto-assigned: Fatal / ZTP compliance breach in audit"
            } else {
                "Auto-assigned: Audit score below 70% threshold"
            };
            db::insert(
                &st.db,
                "coaching",
                as_doc(json!({
                    "id": &coach_id,
                    "interaction_id": &audit_id,
                    "agent_id": &agent_id,
                    "agent_name": if agent_name.is_empty() { &agent_id } else { &agent_name },
                    "form_id": &form_id,
                    "process_name": &process_name,
                    "score": score,
                    "status": "open",
                    "reason": reason,
                    "created_by": doc_str(actor, "user_id"),
                    "created_at": now(),
                })),
            )
            .await?;
        }
    }
    Ok(())
}

async fn create_audit(
    State(st): State<AppState>,
    Qa(m): Qa,
    Json(raw): Json<Map<String, Value>>,
) -> ApiResult<Json<Document>> {
    let actor = doc_str(&m, "name");
    let mut doc = build_audit_doc(raw, &actor, None);
    doc.insert("created_by_id", json!(doc_str(&m, "user_id")));
    doc.insert("created_at", json!(now()));
    doc.insert("updated_at", json!(now()));
    db::insert(&st.db, "transmon_audits", doc.clone()).await?;
    sync_audit_to_interaction_and_coaching(&st, &doc, &m).await?;
    Ok(Json(doc))
}

async fn update_audit(
    State(st): State<AppState>,
    Qa(m): Qa,
    Path(audit_id): Path<String>,
    Json(raw): Json<Map<String, Value>>,
) -> ApiResult<Json<Document>> {
    let existing = db::find_one(
        &st.db,
        "transmon_audits",
        as_doc(json!({ "$or": [{ "Audit Id": &audit_id }, { "id": &audit_id }] })),
    )
    .await?
    .ok_or_else(|| AppError::not_found("Audit record not found"))?;
    let role = role_of(&m);
    if role == "qa_auditor" {
        let uid = doc_str(&m, "user_id");
        let name = doc_str(&m, "name");
        let owner_id = doc_str(&existing, "created_by_id");
        let owner_name = doc_str(&existing, "Created By");
        if owner_id != uid && owner_name != name {
            return Err(AppError::forbidden(
                "QA Auditors can only edit their own submitted audits",
            ));
        }
    }
    let key_id = doc_str(&existing, "id");
    let prev_score = doc_f64(&existing, "audit_score");
    let actor = doc_str(&m, "name");
    let mut doc = build_audit_doc(raw, &actor, Some(&key_id));
    doc.insert("updated_at", json!(now()));
    db::set_fields(
        &st.db,
        "transmon_audits",
        as_doc(json!({ "id": &key_id })),
        doc.clone(),
    )
    .await?;
    let new_score = doc_f64(&doc, "audit_score");
    db::insert(
        &st.db,
        "score_audit",
        as_doc(json!({
            "id": new_id(),
            "interaction_id": &key_id,
            "audit_id": &key_id,
            "previous_score": prev_score,
            "new_score": new_score,
            "changed_by": doc_str(&m, "user_id"),
            "changed_by_name": &actor,
            "reason": "Audit Form Update",
            "created_at": now(),
        })),
    )
    .await?;
    sync_audit_to_interaction_and_coaching(&st, &doc, &m).await?;
    Ok(Json(doc))
}

fn parse_csv_bytes(bytes: &[u8]) -> ApiResult<Vec<Document>> {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim_start_matches('\u{feff}');
    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(trimmed.as_bytes());
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|_| AppError::bad("Invalid CSV headers"))?
        .iter()
        .map(|h| h.trim().to_string())
        .collect();
    let mut out = Vec::new();
    for rec in rdr.records().take(MAX_IMPORT_ROWS) {
        let rec = rec.map_err(|_| AppError::bad("Malformed CSV row"))?;
        let mut map = Map::new();
        let mut non_empty = false;
        for (idx, h) in headers.iter().enumerate() {
            let val = rec.get(idx).unwrap_or("").trim();
            if !val.is_empty() {
                non_empty = true;
            }
            if !h.is_empty() {
                map.insert(h.clone(), Value::String(val.to_string()));
            }
        }
        if non_empty {
            out.push(parse_transmon_row(map));
        }
    }
    Ok(out)
}

fn cell_to_string(c: &Data) -> String {
    match c {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => f.to_string(),
        Data::Bool(b) => b.to_string(),
        other => other.to_string().trim().to_string(),
    }
}

fn parse_excel_bytes(bytes: &[u8]) -> ApiResult<Vec<Document>> {
    let cursor = Cursor::new(bytes);
    let mut wb = open_workbook_auto_from_rs(cursor)
        .map_err(|_| AppError::bad("Invalid or unsupported Excel file"))?;
    let sheet_name = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| AppError::bad("Excel workbook has no sheets"))?;
    let range = wb
        .worksheet_range(&sheet_name)
        .map_err(|_| AppError::bad("Failed to read Excel worksheet"))?;
    let mut rows = range.rows();
    let header_row = rows
        .next()
        .ok_or_else(|| AppError::bad("Excel file is empty"))?;
    let headers: Vec<String> = header_row.iter().map(cell_to_string).collect();
    let mut out = Vec::new();
    for row in rows.take(MAX_IMPORT_ROWS) {
        let mut map = Map::new();
        let mut non_empty = false;
        for (idx, h) in headers.iter().enumerate() {
            let val = row.get(idx).map(cell_to_string).unwrap_or_default();
            if !val.is_empty() {
                non_empty = true;
            }
            if !h.is_empty() {
                map.insert(h.clone(), Value::String(val));
            }
        }
        if non_empty {
            out.push(parse_transmon_row(map));
        }
    }
    Ok(out)
}

async fn import_records(
    State(st): State<AppState>,
    Qa(_m): Qa,
    mut multipart: Multipart,
) -> ApiResult<Json<Value>> {
    let mut file_name = String::new();
    let mut bytes = Vec::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::bad("Invalid upload"))?
    {
        if field.name() == Some("file") {
            file_name = field.file_name().unwrap_or("import.csv").to_lowercase();
            let data = field
                .bytes()
                .await
                .map_err(|_| AppError::bad("Failed to read file"))?;
            if data.len() > MAX_IMPORT_BYTES {
                return Err(AppError::bad("File exceeds 25 MB limit"));
            }
            bytes = data.to_vec();
            break;
        }
    }
    if bytes.is_empty() {
        return Err(AppError::bad("No file uploaded"));
    }
    let records = if file_name.ends_with(".csv") {
        parse_csv_bytes(&bytes)?
    } else if file_name.ends_with(".xlsx") || file_name.ends_with(".xls") {
        parse_excel_bytes(&bytes)?
    } else {
        return Err(AppError::bad(
            "Only .csv, .xls, or .xlsx files are supported",
        ));
    };
    if records.is_empty() {
        return Err(AppError::bad("No valid records found in the uploaded file"));
    }

    let mut inserted = 0usize;
    let mut updated = 0usize;
    for r in &records {
        let audit_id = doc_str(r, "Audit Id");
        let flt = as_doc(json!({ "Audit Id": &audit_id }));
        let existed = db::find_one(&st.db, "transmon_audits", flt.clone())
            .await?
            .is_some();
        db::upsert_set(&st.db, "transmon_audits", flt, r.clone(), Document::new()).await?;
        if existed {
            updated += 1;
        } else {
            inserted += 1;
        }
    }

    Ok(Json(json!({
        "ok": true,
        "total_parsed": records.len(),
        "inserted": inserted,
        "updated": updated,
        "message": format!("Successfully processed {} audit records ({inserted} new, {updated} updated).", records.len())
    })))
}

#[derive(Deserialize)]
struct ExportQuery {
    #[serde(default)]
    process_name: String,
    #[serde(default)]
    search_query: String,
}

async fn export_records(
    State(st): State<AppState>,
    Staff(_m): Staff,
    QueryParams(q): QueryParams<ExportQuery>,
) -> ApiResult<Response> {
    let flt = build_audit_filter(&q.process_name, "", &q.search_query);
    let docs = db::find(
        &st.db,
        "transmon_audits",
        DbQuery::new(flt).limit(MAX_EXPORT_ROWS),
    )
    .await?;
    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record(TRANSMON_COLUMNS)
        .map_err(|_| AppError::internal("CSV write failed"))?;
    for d in &docs {
        let row: Vec<String> = TRANSMON_COLUMNS
            .iter()
            .map(|c| {
                let v = doc_str(d, c);
                if v.is_empty() && *c == "CadenceCX Id" {
                    doc_str(d, "Transmon Id")
                } else {
                    v
                }
            })
            .collect();
        wtr.write_record(&row)
            .map_err(|_| AppError::internal("CSV write failed"))?;
    }
    let csv_bytes = wtr
        .into_inner()
        .map_err(|_| AppError::internal("CSV flush failed"))?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"FinalReport.csv\"",
        )
        .body(Body::from(csv_bytes))
        .map_err(|_| AppError::internal("Response build failed"))
}

#[derive(Deserialize)]
struct SamplingPlanIn {
    #[serde(default = "default_sm")]
    process_name: String,
    #[serde(default = "default_sample_count")]
    sample_count: usize,
    #[serde(default)]
    from_date: Option<String>,
    #[serde(default)]
    to_date: Option<String>,
    #[serde(default = "default_true")]
    previous_sampling: bool,
    #[serde(default = "default_normal")]
    audit_type: String,
    #[serde(default)]
    year: Option<String>,
    #[serde(default)]
    month: Option<String>,
    #[serde(default)]
    week: Option<String>,
    sampling_to: String,
}

fn default_sm() -> String {
    "SM FORM".into()
}
fn default_sample_count() -> usize {
    10
}
fn default_true() -> bool {
    true
}
fn default_normal() -> String {
    "Normal".into()
}

async fn generate_sampling(
    State(st): State<AppState>,
    Qa(m): Qa,
    Json(body): Json<SamplingPlanIn>,
) -> ApiResult<Json<Value>> {
    let count = body.sample_count.clamp(1, 500);
    let flt = build_audit_filter(&body.process_name, "", "");
    let mut candidates = db::find(&st.db, "transmon_audits", DbQuery::new(flt).limit(5000)).await?;
    if candidates.is_empty() {
        candidates = db::find(
            &st.db,
            "transmon_audits",
            DbQuery::new(Document::new()).limit(5000),
        )
        .await?;
    }
    if !body.previous_sampling {
        let prev = db::distinct(&st.db, "transmon_sampling", "sample_ids", Document::new()).await?;
        let mut prev_ids: HashSet<String> = HashSet::new();
        for v in prev {
            if let Some(arr) = v.as_array() {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        prev_ids.insert(s.to_string());
                    }
                }
            } else if let Some(s) = v.as_str() {
                prev_ids.insert(s.to_string());
            }
        }
        candidates.retain(|c| !prev_ids.contains(&doc_str(c, "Audit Id")));
    }

    let target_k = count.min(candidates.len());
    let mut sampled: Vec<Document> = Vec::new();
    if body.audit_type == "Targeted" {
        let (targeted, mut rest): (Vec<_>, Vec<_>) = candidates
            .into_iter()
            .partition(|c| doc_str(c, "Fatal Status") == "Yes" || doc_f64(c, "audit_score") < 70.0);
        sampled.extend(targeted.into_iter().take(target_k));
        if sampled.len() < target_k {
            let need = target_k - sampled.len();
            rest.shuffle(&mut rand::thread_rng());
            sampled.extend(rest.into_iter().take(need));
        }
    } else {
        candidates.shuffle(&mut rand::thread_rng());
        sampled = candidates.into_iter().take(target_k).collect();
    }

    let sample_ids: Vec<String> = sampled
        .iter()
        .map(|s| doc_str(s, "Audit Id"))
        .filter(|s| !s.is_empty())
        .collect();
    let short_id = new_id().chars().take(8).collect::<String>();
    let plan = json!({
        "id": format!("samp-{short_id}"),
        "process_name": body.process_name,
        "sample_count": count,
        "actual_generated": sampled.len(),
        "from_date": body.from_date.unwrap_or_else(|| "2026-11-01".into()),
        "to_date": body.to_date.unwrap_or_else(|| "2026-11-26".into()),
        "previous_sampling": body.previous_sampling,
        "audit_type": body.audit_type,
        "year": body.year.unwrap_or_else(|| "2026".into()),
        "month": body.month.unwrap_or_else(|| "November".into()),
        "week": body.week.unwrap_or_else(|| "Week 4".into()),
        "sampling_to": body.sampling_to,
        "sample_ids": sample_ids,
        "samples": sampled.into_iter().take(20).collect::<Vec<_>>(),
        "created_by": doc_str(&m, "user_id"),
        "created_by_name": doc_str(&m, "name"),
        "created_at": now(),
    });

    Ok(Json(json!({
        "ok": true,
        "count_generated": sample_ids.len(),
        "plan": plan
    })))
}

async fn save_sampling(
    State(st): State<AppState>,
    Qa(m): Qa,
    Json(mut plan): Json<Document>,
) -> ApiResult<Json<Value>> {
    let plan_id = {
        let id = doc_str(&plan, "id");
        if id.is_empty() {
            format!("samp-{}", &new_id()[..8])
        } else {
            id
        }
    };
    plan.insert("id", plan_id.clone());
    plan.insert("status", "Saved");
    plan.insert("saved_at", now());
    plan.insert("saved_by", doc_str(&m, "user_id"));
    plan.insert("saved_by_name", doc_str(&m, "name"));

    db::upsert_set(
        &st.db,
        "transmon_sampling",
        as_doc(json!({ "id": &plan_id })),
        plan.clone(),
        Document::new(),
    )
    .await?;

    let sampling_to = doc_str(&plan, "sampling_to");
    let process_name = doc_str(&plan, "process_name");
    let audit_type = doc_str(&plan, "audit_type");
    let sample_ids: Vec<String> = doc_array(&plan, "sample_ids")
        .into_iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .take(500)
        .collect();
    let mut assigned_count = 0usize;
    for sid in &sample_ids {
        let Some(audit) = db::find_one(
            &st.db,
            "transmon_audits",
            as_doc(json!({ "Audit Id": sid })),
        )
        .await?
        else {
            continue;
        };
        let exists = db::find_one(
            &st.db,
            "qa_assignments",
            as_doc(
                json!({ "interaction_id": sid, "status": { "$in": ["pending", "in_progress"] } }),
            ),
        )
        .await?;
        if exists.is_some() {
            continue;
        }
        let assign = as_doc(json!({
            "id": new_id(),
            "interaction_id": sid,
            "agent_id": doc_str(&audit, "Agentid"),
            "agent_name": doc_str(&audit, "Agentname"),
            "channel": "audit",
            "form_id": doc_str(&audit, "Form Id"),
            "form_name": doc_str(&audit, "Form Id"),
            "score_at_assignment": doc_f64(&audit, "audit_score"),
            "evaluator_id": if sampling_to.is_empty() { doc_str(&m, "user_id") } else { sampling_to.clone() },
            "evaluator_name": if sampling_to.is_empty() { doc_str(&m, "name") } else { sampling_to.clone() },
            "status": "pending",
            "source": format!("transmon-sampling-{audit_type}"),
            "due_at": now(),
            "assigned_by": doc_str(&m, "user_id"),
            "assigned_by_name": doc_str(&m, "name"),
            "assigned_at": now(),
            "note": format!("Auto-sampled from {process_name}"),
            "completed_at": "",
            "outcome": "",
            "review_note": ""
        }));
        db::insert(&st.db, "qa_assignments", assign).await?;
        assigned_count += 1;
    }

    Ok(Json(json!({
        "ok": true,
        "plan_id": plan_id,
        "status": "Saved",
        "assigned_evaluations": assigned_count,
        "message": format!("Successfully saved sampling plan {plan_id} with {} sample records.", sample_ids.len())
    })))
}

async fn list_sampling_processes(
    State(st): State<AppState>,
    Staff(_m): Staff,
) -> ApiResult<Json<Vec<Document>>> {
    let plans = db::find(
        &st.db,
        "transmon_sampling",
        DbQuery::new(Document::new())
            .sort(as_doc(json!({ "saved_at": -1 })))
            .limit(100),
    )
    .await?;
    Ok(Json(plans))
}

async fn delete_sampling_process(
    State(st): State<AppState>,
    Qa(_m): Qa,
    Path(process_id): Path<String>,
) -> ApiResult<Json<Value>> {
    let deleted = db::delete_one(
        &st.db,
        "transmon_sampling",
        as_doc(json!({ "id": &process_id })),
    )
    .await?;
    if deleted == 0 {
        return Err(AppError::not_found("Sampling process not found"));
    }
    Ok(Json(
        json!({ "ok": true, "message": "Sampling process deleted" }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_transmon_row_maps_cadence_id_and_scores() {
        let mut raw = Map::new();
        raw.insert("Audit Id".into(), json!("PID0053_001-17033"));
        raw.insert("Form Id".into(), json!("PID0053_001"));
        raw.insert("Transmon Id".into(), json!("427924"));
        raw.insert("Audit Score".into(), json!("92.5"));
        raw.insert("Fatal Count".into(), json!("1"));

        let doc = parse_transmon_row(raw);
        assert_eq!(doc_str(&doc, "id"), "PID0053_001-17033");
        assert_eq!(doc_str(&doc, "CadenceCX Id"), "427924");
        assert_eq!(doc_str(&doc, "process_name"), "SM FORM");
        assert!((doc_f64(&doc, "audit_score") - 92.5).abs() < f64::EPSILON);
        assert_eq!(doc_i64(&doc, "fatal_count"), 1);
        assert_eq!(doc_str(&doc, "fatal_status"), "Yes");
    }
}
