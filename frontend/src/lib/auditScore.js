// Live preview of the audit score. The stored score is always recalculated by the server
// (backend-rs/src/audit_score.rs): keep the two in step.

export const DEFAULT_SCORING_OPTIONS = "Yes:100, No:0, NA:na";

export function parseScoringOptions(raw) {
  return String(raw || DEFAULT_SCORING_OPTIONS)
    .split(",")
    .map((part) => {
      const [label, value] = part.split(":").map((s) => s.trim());
      if (!label) return null;
      const lower = label.toLowerCase();
      const isNa = lower === "na" || String(value || "").toLowerCase() === "na";
      const pct = isNa ? 0 : Number(value ?? (lower === "no" || lower === "fail" ? 0 : 100));
      return { label, pct: Number.isFinite(pct) ? pct : 0, isNa };
    })
    .filter(Boolean);
}

export const questionWeight = (weight) => (Number(weight) > 0 ? Number(weight) : 1);

const round2 = (n) => Math.round(n * 100) / 100;
const percentOf = (earned, possible) => (possible > 0 ? round2((earned / possible) * 100) : 0);

export function computeMetrics(rows, ztp) {
  const ztpYes = String(ztp || "").toLowerCase() === "yes";
  let scorable = 0;
  let scoring = 0;
  let fatalCount = 0;
  const domains = new Map();
  for (const row of rows) {
    const domain = row.domain || "General";
    if (!domains.has(domain)) domains.set(domain, { scorable: 0, scoring: 0 });
    const option = (row.parsedOptions || []).find((o) => o.label === row.option);
    if (!option || option.isNa) continue;
    const weight = questionWeight(row.weight);
    const earned = (weight * option.pct) / 100;
    scorable += weight;
    scoring += earned;
    domains.get(domain).scorable += weight;
    domains.get(domain).scoring += earned;
    if (row.auto_fail && option.pct === 0) fatalCount += 1;
  }
  return {
    scorable: round2(scorable),
    scoring: round2(scoring),
    auditScore: fatalCount > 0 || ztpYes ? 0 : percentOf(scoring, scorable),
    fatalCount,
    ztpYes,
    domainBreakdown: Array.from(domains, ([domain, d]) => ({
      domain,
      scorable: round2(d.scorable),
      scoring: round2(d.scoring),
      pct: percentOf(d.scoring, d.scorable),
    })),
  };
}

/** Why the answers cannot be submitted yet, or "" when they can. */
export function answersProblem(rows, metrics) {
  const missing = rows.find((r) => !(r.parsedOptions || []).some((o) => o.label === r.option));
  if (missing) return `Choose an answer for "${missing.parameter}"`;
  if (rows.length > 0 && metrics.scorable === 0 && !metrics.ztpYes) {
    return "Answer at least one question: every answer is NA";
  }
  return "";
}

/** True when a required form field has no usable value (handles lists, grids and files). */
export function isBlank(value) {
  if (value === null || value === undefined || value === false) return true;
  if (Array.isArray(value)) return value.length === 0;
  if (typeof value === "object") return value.name ? false : Object.values(value).every(isBlank);
  return !String(value).trim();
}
