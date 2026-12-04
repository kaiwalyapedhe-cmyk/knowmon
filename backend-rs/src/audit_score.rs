//! Scoring of the configurable Audit Form.
//!
//! The browser shows a live preview (`frontend/src/lib/auditScore.js`, same rules), but the
//! stored score is always computed here from the form definition and the chosen options.

use crate::error::{ApiResult, AppError};
use crate::util::{doc_array, doc_bool, doc_str, round2, Document, Map, Value};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};

const DEFAULT_OPTIONS: &str = "Yes:100, No:0, NA:na";
const MAX_QUESTIONS: usize = 500;
const MAX_OPTIONS: usize = 50;
const PASS_PERCENT: f64 = 60.0;
/// Audits below this score (or fatal ones) are sent to coaching.
pub const COACHING_THRESHOLD: f64 = 70.0;

#[derive(Debug, Clone, PartialEq)]
struct ScoringOption {
    label: String,
    percent: f64,
    is_na: bool,
}

#[derive(Debug, Clone)]
pub struct Question {
    id: String,
    name: String,
    domain: String,
    weight: f64,
    auto_fail: bool,
    options: Vec<ScoringOption>,
}

#[derive(Debug, Default)]
pub struct AuditScore {
    pub score: f64,
    pub scorable: f64,
    pub scoring: f64,
    pub fatal_count: i64,
    pub fatal: bool,
    /// False when the form has nothing to score: such audits never affect an agent.
    pub scored: bool,
    pub domains: Vec<Value>,
    /// Per-question outcome, in the shape the interaction page renders.
    pub results: Vec<Value>,
}

fn parse_option(part: &str) -> Option<ScoringOption> {
    let mut pieces = part.split(':').map(str::trim);
    let label = pieces.next().filter(|l| !l.is_empty())?;
    let value = pieces.next();
    let lower = label.to_lowercase();
    let is_na = lower == "na" || value.is_some_and(|v| v.eq_ignore_ascii_case("na"));
    let percent = match value {
        _ if is_na => 0.0,
        Some(v) => v
            .parse()
            .ok()
            .filter(|p: &f64| p.is_finite())
            .unwrap_or(0.0),
        None if lower == "no" || lower == "fail" => 0.0,
        None => 100.0,
    };
    debug_assert!(percent.is_finite());
    debug_assert!(!label.is_empty());
    Some(ScoringOption {
        label: label.to_string(),
        percent,
        is_na,
    })
}

fn parse_options(raw: &str) -> Vec<ScoringOption> {
    let source = if raw.is_empty() { DEFAULT_OPTIONS } else { raw };
    let options: Vec<ScoringOption> = source
        .split(',')
        .take(MAX_OPTIONS)
        .filter_map(parse_option)
        .collect();
    debug_assert!(options.len() <= MAX_OPTIONS);
    debug_assert!(options.iter().all(|o| !o.label.is_empty()));
    options
}

fn first_text(map: &Map<String, Value>, keys: &[&str], fallback: &str) -> String {
    debug_assert!(!keys.is_empty());
    debug_assert!(!fallback.is_empty());
    keys.iter()
        .map(|k| doc_str(map, k).trim().to_string())
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn question(map: &Map<String, Value>, fallback_id: &str, name_keys: &[&str]) -> Question {
    debug_assert!(!name_keys.is_empty());
    let weight = map.get("weight").and_then(Value::as_f64).unwrap_or(1.0);
    let auto_fail = doc_bool(map, "auto_fail");
    let parsed = Question {
        id: first_text(map, &["id"], fallback_id),
        name: first_text(map, name_keys, "Question"),
        domain: first_text(map, &["domain"], "General"),
        weight: if weight > 0.0 { weight } else { 1.0 },
        auto_fail,
        options: parse_options(&doc_str(map, "scoring_options")),
    };
    debug_assert!(parsed.weight > 0.0);
    parsed
}

/// The scoring questions of a form: its layout sections, or its rubric criteria when the
/// form predates the layout builder.
pub fn questions_of(form: &Document) -> Vec<Question> {
    let sections = doc_array(form, "sections");
    let has_layout = sections
        .first()
        .and_then(|s| s.get("kind"))
        .and_then(Value::as_str)
        .is_some_and(|k| !k.is_empty());
    let questions: Vec<Question> = if has_layout {
        sections
            .iter()
            .filter_map(Value::as_object)
            .filter(|s| doc_str(s, "kind") == "scoring")
            .flat_map(|s| doc_array(s, "questions"))
            .filter_map(|q| q.as_object().cloned())
            .take(MAX_QUESTIONS)
            .map(|q| question(&q, "question", &["parameter", "question"]))
            .collect()
    } else {
        doc_array(form, "criteria")
            .iter()
            .filter_map(Value::as_object)
            .take(MAX_QUESTIONS)
            .enumerate()
            .map(|(i, c)| {
                let mut q = question(c, &format!("c-{i}"), &["parameter", "name"]);
                if doc_str(c, "domain").trim().is_empty() {
                    q.domain = if q.auto_fail { "Compliance" } else { "Quality" }.to_string();
                }
                q
            })
            .collect()
    };
    debug_assert!(questions.len() <= MAX_QUESTIONS);
    if questions.is_empty() && !has_layout {
        // Same single question the form shows when nothing is configured.
        return vec![question(&Map::new(), "default-0", &["name"])];
    }
    debug_assert!(questions.iter().all(|q| !q.id.is_empty()));
    questions
}

fn chosen<'q>(
    q: &'q Question,
    answer: Option<&Map<String, Value>>,
) -> ApiResult<&'q ScoringOption> {
    debug_assert!(!q.id.is_empty());
    debug_assert!(!q.name.is_empty());
    let label = answer.map(|a| doc_str(a, "option")).unwrap_or_default();
    q.options
        .iter()
        .find(|o| o.label == label)
        .ok_or_else(|| AppError::bad(format!("Choose an answer for \"{}\"", q.name)))
}

fn result_row(q: &Question, option: &ScoringOption, answer: Option<&Map<String, Value>>) -> Value {
    debug_assert!(!option.is_na, "NA answers are not scored");
    debug_assert!(option.percent.is_finite());
    let text = |key: &str| {
        answer
            .map(|a| doc_str(a, key).trim().to_string())
            .filter(|s| !s.is_empty() && s != "None selected")
    };
    let reason: Vec<String> = [text("reason"), text("remarks")]
        .into_iter()
        .flatten()
        .collect();
    json!({
        "id": &q.id,
        "name": &q.name,
        "score": option.percent,
        "passed": option.percent >= PASS_PERCENT,
        "auto_fail": q.auto_fail,
        "weight": q.weight,
        "reason": reason.join(" — "),
    })
}

fn percent_of(earned: f64, possible: f64) -> f64 {
    debug_assert!(possible >= 0.0);
    debug_assert!(earned.is_finite());
    if possible > 0.0 {
        round2(earned / possible * 100.0)
    } else {
        0.0
    }
}

fn domain_rows(domains: BTreeMap<String, (f64, f64)>) -> Vec<Value> {
    debug_assert!(domains.len() <= MAX_QUESTIONS);
    debug_assert!(domains.keys().all(|d| !d.is_empty()));
    domains
        .into_iter()
        .map(|(domain, (possible, earned))| {
            json!({
                "domain": domain,
                "scorable": round2(possible),
                "scoring": round2(earned),
                "pct": percent_of(earned, possible),
            })
        })
        .collect()
}

/// Score `answers` against `questions`. Every question must be answered, and at least one
/// answer must count, otherwise an untouched form would be stored as a 0% audit.
pub fn score(questions: &[Question], answers: &[Value], ztp: bool) -> ApiResult<AuditScore> {
    debug_assert!(questions.len() <= MAX_QUESTIONS);
    let by_id: HashMap<String, &Map<String, Value>> = answers
        .iter()
        .filter_map(Value::as_object)
        .map(|a| (doc_str(a, "id"), a))
        .collect();
    let mut out = AuditScore::default();
    let mut domains: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for q in questions {
        let answer = by_id.get(&q.id).copied();
        let option = chosen(q, answer)?;
        let domain = domains.entry(q.domain.clone()).or_default();
        if option.is_na {
            continue;
        }
        let earned = q.weight * option.percent / 100.0;
        out.scorable += q.weight;
        out.scoring += earned;
        domain.0 += q.weight;
        domain.1 += earned;
        if q.auto_fail && option.percent == 0.0 {
            out.fatal_count += 1;
        }
        out.results.push(result_row(q, option, answer));
    }
    if !questions.is_empty() && out.scorable == 0.0 && !ztp {
        return Err(AppError::bad(
            "Answer at least one question: every answer is NA",
        ));
    }
    out.scored = out.scorable > 0.0 || ztp;
    out.fatal = out.fatal_count > 0 || ztp;
    if !out.fatal {
        out.score = percent_of(out.scoring, out.scorable);
    }
    out.scorable = round2(out.scorable);
    out.scoring = round2(out.scoring);
    out.domains = domain_rows(domains);
    debug_assert!(out.score.is_finite());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::as_doc;

    fn form() -> Document {
        as_doc(json!({ "sections": [
            { "kind": "metadata", "fields": [] },
            { "kind": "scoring", "questions": [
                { "id": "a", "parameter": "Greeting", "domain": "Quality", "weight": 1 },
                { "id": "b", "parameter": "Accuracy", "domain": "Quality", "weight": 3,
                  "scoring_options": "5:100, 4:80, 1:20, NA:na" },
                { "id": "c", "parameter": "Privacy", "domain": "Compliance", "weight": 2, "auto_fail": true },
            ]},
        ]}))
    }

    fn answers(a: &str, b: &str, c: &str) -> Vec<Value> {
        vec![
            json!({ "id": "a", "option": a }),
            json!({ "id": "b", "option": b, "reason": "SOP Gap", "weight": 999, "percent": 100 }),
            json!({ "id": "c", "option": c }),
        ]
    }

    #[test]
    fn weights_and_na_answers_follow_the_form_definition() {
        let out = score(&questions_of(&form()), &answers("No", "4", "NA"), false).unwrap();
        assert!((out.score - 60.0).abs() < 1e-9); // 2.4 of 4
        assert!((out.scorable - 4.0).abs() < 1e-9);
        assert_eq!(out.results.len(), 2);
        assert!(out.scored && !out.fatal);
        assert_eq!(out.results[1]["reason"], "SOP Gap");
    }

    #[test]
    fn fatal_answer_or_ztp_zeroes_the_score() {
        let questions = questions_of(&form());
        let fatal = score(&questions, &answers("Yes", "5", "No"), false).unwrap();
        assert!(fatal.fatal && fatal.fatal_count == 1 && fatal.score == 0.0);
        let ztp = score(&questions, &answers("NA", "NA", "NA"), true).unwrap();
        assert!(ztp.fatal && ztp.scored && ztp.score == 0.0);
    }

    #[test]
    fn untouched_incomplete_or_unknown_answers_are_rejected() {
        let questions = questions_of(&form());
        assert!(score(&questions, &answers("NA", "NA", "NA"), false).is_err());
        assert!(score(&questions, &answers("Yes", "5", "Maybe"), false).is_err());
        assert!(score(&questions, &answers("Yes", "5", "Yes")[..2], false).is_err());
    }

    #[test]
    fn forms_without_a_layout_use_their_criteria() {
        let legacy = as_doc(json!({ "criteria": [
            { "id": "q1", "name": "SOP", "weight": 2.0 },
            { "id": "q2", "name": "Safety", "weight": 1.0, "auto_fail": true },
        ]}));
        let questions = questions_of(&legacy);
        assert_eq!(questions[1].domain, "Compliance");
        let given = [
            json!({ "id": "q1", "option": "Yes" }),
            json!({ "id": "q2", "option": "NA" }),
        ];
        assert!((score(&questions, &given, false).unwrap().score - 100.0).abs() < 1e-9);
    }

    #[test]
    fn metadata_only_forms_are_stored_unscored() {
        let only_fields = as_doc(json!({ "sections": [{ "kind": "metadata", "fields": [] }] }));
        let out = score(&questions_of(&only_fields), &[], false).unwrap();
        assert!(!out.scored && !out.fatal);
        assert_eq!(questions_of(&Document::new()).len(), 1);
    }
}
