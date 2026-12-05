//! Bottom-quartile (BQ) ranking of agents by QA score, for one process (QA form) and month.
//!
//! Pure calculation, so it can be tested on its own. `routes/performance.rs` loads the scored
//! interactions, applies who-may-see-what and stores the monthly snapshots.

use chrono::{DateTime, Duration, Months, NaiveDate, Utc};
use serde::Serialize;
use std::collections::BTreeMap;

/// Agents need at least this many scored audits in the month to be ranked.
pub const MIN_AUDITS: usize = 5;
/// Quartiles mean nothing with fewer ranked agents than this.
pub const MIN_AGENTS: usize = 4;
/// Most audits read for one process and month.
pub const MAX_AUDITS: usize = 20_000;
/// Report months follow India Standard Time (UTC+05:30), so an audit at 00:30 on the 1st
/// belongs to the new month.
const IST_OFFSET_MINUTES: i64 = 330;

/// One scored audit of an agent.
#[derive(Debug, Clone, PartialEq)]
pub struct Audit {
    pub agent_id: String,
    pub agent_name: String,
    pub score: f64,
    pub fatal: bool,
}

/// An agent's month: averages, and their place in the ranking when they have enough audits.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AgentRow {
    pub agent_id: String,
    pub agent_name: String,
    pub audits: usize,
    pub average: f64,
    pub fatal: usize,
    /// 1 = best. Agents with the same average share a rank.
    pub rank: Option<usize>,
    /// 1 = top quartile, 4 = bottom quartile (BQ).
    pub quartile: Option<u8>,
    pub bq: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ranking {
    /// Ranked agents best first, then the agents with too few audits.
    pub agents: Vec<AgentRow>,
    pub ranked: usize,
    pub bq_count: usize,
    /// Highest average still in the bottom quartile.
    pub cutoff: Option<f64>,
    pub enough_agents: bool,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn month_start(month: &str) -> Option<NaiveDate> {
    if month.len() != 7 {
        return None;
    }
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()
}

fn ist_midnight_utc(day: NaiveDate) -> Option<DateTime<Utc>> {
    let local = day.and_hms_opt(0, 0, 0)?;
    Some((local - Duration::minutes(IST_OFFSET_MINUTES)).and_utc())
}

/// UTC bounds `[start, end)` of a report month written `YYYY-MM`.
pub fn month_bounds(month: &str) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let first = month_start(month)?;
    let next = first.checked_add_months(Months::new(1))?;
    let bounds = (ist_midnight_utc(first)?, ist_midnight_utc(next)?);
    debug_assert!(bounds.0 < bounds.1);
    debug_assert!(bounds.1 - bounds.0 <= Duration::days(31));
    Some(bounds)
}

/// The month before `month`, or `None` when `month` is not `YYYY-MM`.
pub fn previous_month(month: &str) -> Option<String> {
    let first = month_start(month)?;
    let prev = first.checked_sub_months(Months::new(1))?;
    let out = prev.format("%Y-%m").to_string();
    debug_assert_eq!(out.len(), 7);
    debug_assert!(out.as_str() < month);
    Some(out)
}

/// The current month in India Standard Time.
pub fn current_month(now: DateTime<Utc>) -> String {
    let local = now + Duration::minutes(IST_OFFSET_MINUTES);
    let out = local.format("%Y-%m").to_string();
    debug_assert_eq!(out.len(), 7);
    debug_assert!(month_start(&out).is_some());
    out
}

/// Group audits by agent. Audits not linked to an agent account are left out.
pub fn summarize(audits: &[Audit]) -> Vec<AgentRow> {
    debug_assert!(audits.len() <= MAX_AUDITS + 1);
    let mut sums: BTreeMap<&str, (String, usize, f64, usize)> = BTreeMap::new();
    for a in audits.iter().filter(|a| !a.agent_id.trim().is_empty()) {
        let entry = sums
            .entry(a.agent_id.as_str())
            .or_insert_with(|| (String::new(), 0, 0.0, 0));
        if entry.0.is_empty() {
            entry.0 = a.agent_name.clone();
        }
        entry.1 += 1;
        entry.2 += a.score.clamp(0.0, 100.0);
        entry.3 += usize::from(a.fatal);
    }
    let rows: Vec<AgentRow> = sums
        .into_iter()
        .map(|(id, (name, n, total, fatal))| AgentRow {
            agent_id: id.to_string(),
            agent_name: name,
            audits: n,
            average: round2(total / n as f64),
            fatal,
            rank: None,
            quartile: None,
            bq: false,
        })
        .collect();
    debug_assert!(rows.iter().all(|r| r.audits > 0));
    rows
}

/// Rank agents with at least `min_audits` audits. Ties share a rank and a quartile, so every
/// agent tied at the bottom-quartile boundary is included in BQ.
pub fn rank(rows: Vec<AgentRow>, min_audits: usize) -> Ranking {
    debug_assert!(min_audits > 0);
    let (mut eligible, mut rest): (Vec<AgentRow>, Vec<AgentRow>) =
        rows.into_iter().partition(|r| r.audits >= min_audits);
    eligible.sort_by(|a, b| {
        a.average
            .total_cmp(&b.average)
            .then_with(|| a.agent_id.cmp(&b.agent_id))
    });
    let n = eligible.len();
    let enough_agents = n >= MIN_AGENTS;
    if enough_agents {
        assign_places(&mut eligible);
    }
    eligible.reverse();
    rest.sort_by(|a, b| {
        b.audits
            .cmp(&a.audits)
            .then_with(|| a.agent_id.cmp(&b.agent_id))
    });
    let bq: Vec<&AgentRow> = eligible.iter().filter(|r| r.bq).collect();
    let cutoff = bq.iter().map(|r| r.average).reduce(f64::max);
    let bq_count = bq.len();
    eligible.extend(rest);
    debug_assert!(bq_count <= n);
    debug_assert!(enough_agents || bq_count == 0);
    Ranking {
        agents: eligible,
        ranked: if enough_agents { n } else { 0 },
        bq_count,
        cutoff,
        enough_agents,
    }
}

/// Set rank and quartile on agents sorted by average, worst first.
fn assign_places(sorted: &mut [AgentRow]) {
    let n = sorted.len();
    debug_assert!(n >= MIN_AGENTS);
    debug_assert!(sorted.windows(2).all(|w| w[0].average <= w[1].average));
    let mut start = 0;
    while start < n {
        let mut end = start + 1;
        while end < n && sorted[end].average == sorted[start].average {
            end += 1;
        }
        // `start` agents score lower than this group, `n - end` score higher.
        let from_bottom = (4 * start / n).min(3);
        let quartile = 4 - from_bottom as u8;
        for row in &mut sorted[start..end] {
            row.rank = Some(n - end + 1);
            row.quartile = Some(quartile);
            row.bq = quartile == 4;
        }
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audits(agent: &str, scores: &[f64]) -> Vec<Audit> {
        scores
            .iter()
            .map(|s| Audit {
                agent_id: agent.into(),
                agent_name: format!("Agent {agent}"),
                score: *s,
                fatal: *s == 0.0,
            })
            .collect()
    }

    fn agents(averages: &[(&str, f64)]) -> Vec<AgentRow> {
        let all: Vec<Audit> = averages
            .iter()
            .flat_map(|(id, avg)| audits(id, &[*avg; MIN_AUDITS]))
            .collect();
        summarize(&all)
    }

    fn row<'a>(r: &'a Ranking, id: &str) -> &'a AgentRow {
        r.agents.iter().find(|a| a.agent_id == id).unwrap()
    }

    #[test]
    fn bottom_quarter_of_eight_agents_is_bq() {
        let r = rank(
            agents(&[
                ("a", 95.0),
                ("b", 90.0),
                ("c", 85.0),
                ("d", 80.0),
                ("e", 75.0),
                ("f", 70.0),
                ("g", 65.0),
                ("h", 60.0),
            ]),
            MIN_AUDITS,
        );
        assert_eq!((r.ranked, r.bq_count, r.cutoff), (8, 2, Some(65.0)));
        assert!(row(&r, "h").bq && row(&r, "g").bq && !row(&r, "f").bq);
        assert_eq!(row(&r, "a").rank, Some(1));
        assert_eq!(row(&r, "a").quartile, Some(1));
        assert_eq!(row(&r, "h").rank, Some(8));
        assert_eq!(r.agents[0].agent_id, "a");
    }

    #[test]
    fn agents_tied_at_the_boundary_are_all_bq() {
        let r = rank(
            agents(&[
                ("a", 90.0),
                ("b", 80.0),
                ("c", 70.0),
                ("d", 70.0),
                ("e", 85.0),
            ]),
            MIN_AUDITS,
        );
        assert!(row(&r, "c").bq && row(&r, "d").bq);
        assert_eq!(row(&r, "c").rank, row(&r, "d").rank);
        assert_eq!(r.bq_count, 2);
    }

    #[test]
    fn too_few_audits_or_agents_are_not_ranked() {
        let mut few = agents(&[("a", 90.0), ("b", 80.0), ("c", 70.0), ("d", 60.0)]);
        few.extend(summarize(&audits("e", &[10.0, 10.0])));
        let r = rank(few, MIN_AUDITS);
        assert_eq!((r.ranked, row(&r, "e").rank), (4, None));
        assert!(!row(&r, "e").bq && row(&r, "d").bq);
        assert_eq!(r.agents.last().unwrap().agent_id, "e");

        let small = rank(agents(&[("a", 90.0), ("b", 50.0), ("c", 40.0)]), MIN_AUDITS);
        assert!(!small.enough_agents);
        assert_eq!((small.ranked, small.bq_count, small.cutoff), (0, 0, None));
    }

    #[test]
    fn summary_averages_counts_fatal_and_skips_unlinked() {
        let mut all = audits("a", &[100.0, 50.0, 0.0]);
        all.extend(audits("", &[10.0]));
        let rows = summarize(&all);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].audits, rows[0].average, rows[0].fatal),
            (3, 50.0, 1)
        );
    }

    #[test]
    fn months_follow_india_time() {
        let (start, end) = month_bounds("2026-12").unwrap();
        assert_eq!(start.to_rfc3339(), "2026-11-30T18:30:00+00:00");
        assert_eq!(end.to_rfc3339(), "2026-12-31T18:30:00+00:00");
        assert_eq!(previous_month("2026-01").as_deref(), Some("2025-12"));
        assert!(month_bounds("2026-13").is_none() && month_bounds("2026-1").is_none());
        let late = DateTime::parse_from_rfc3339("2026-11-30T19:00:00Z")
            .unwrap()
            .to_utc();
        assert_eq!(current_month(late), "2026-12");
    }
}
