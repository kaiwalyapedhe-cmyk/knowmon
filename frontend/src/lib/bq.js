// Helpers for the Performance (bottom quartile) page. Months are "YYYY-MM" in India Standard
// Time, matching the server (backend-rs/src/bq.rs).

const IST_OFFSET_MINUTES = 330;

export function currentMonth(now = new Date()) {
  const ist = new Date(now.getTime() + IST_OFFSET_MINUTES * 60000);
  return `${ist.getUTCFullYear()}-${String(ist.getUTCMonth() + 1).padStart(2, "0")}`;
}

export function previousMonth(month) {
  const [y, m] = month.split("-").map(Number);
  const d = new Date(Date.UTC(y, m - 2, 1));
  return `${d.getUTCFullYear()}-${String(d.getUTCMonth() + 1).padStart(2, "0")}`;
}

/** The last finished month: the one a BQ review normally looks at. */
export const defaultMonth = (now = new Date()) => previousMonth(currentMonth(now));

export const monthLabel = (month) => {
  const [y, m] = month.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, 1)).toLocaleString(undefined, { month: "long", year: "numeric", timeZone: "UTC" });
};

const csvCell = (v) => {
  const s = v === null || v === undefined ? "" : String(v);
  // Quote everything; a leading = + - @ would run as a formula in Excel.
  return `"${(/^[=+\-@]/.test(s) ? `'${s}` : s).replace(/"/g, '""')}"`;
};

export function reportCsv(report) {
  const head = ["Rank", "Agent", "Agent ID", "Audits", "Average", "Fatal", "Quartile", "BQ", "BQ last month"];
  const rows = (report.agents || []).map((a) => [
    a.rank ?? "", a.agent_name, a.agent_id, a.audits, a.average, a.fatal,
    a.quartile ? `Q${a.quartile}` : "Not enough audits", a.bq ? "Yes" : "No",
    a.bq_last_month === null || a.bq_last_month === undefined ? "" : a.bq_last_month ? "Yes" : "No",
  ]);
  return [head, ...rows].map((r) => r.map(csvCell).join(",")).join("\r\n");
}
