import { useCallback, useEffect, useMemo, useState } from "react";
import { AlertTriangle, Download, Loader2, Lock, RefreshCw, Snowflake } from "lucide-react";
import { toast } from "sonner";
import { useApi, errMsg } from "@/lib/api";
import { useMe } from "@/context/MeContext";
import { Empty, NativeSelect, PageHeader, fmtDate, scoreColor } from "@/components/common";
import { Button } from "@/components/ui/button";
import { currentMonth, defaultMonth, monthLabel, reportCsv } from "@/lib/bq";

const QUARTILE_STYLE = {
  1: "bg-emerald-50 text-emerald-700",
  2: "bg-sky-50 text-sky-700",
  3: "bg-amber-50 text-amber-700",
  4: "bg-red-100 text-red-700",
};

function Tile({ label, value, tone = "text-slate-900", testId }) {
  return (
    <div className="card-surface p-4">
      <div className="label-mono">{label}</div>
      <div className={`mt-1 text-2xl font-extrabold ${tone}`} data-testid={testId}>{value}</div>
    </div>
  );
}

function Notice({ children, testId }) {
  return (
    <div data-testid={testId} className="flex items-start gap-2 rounded-md border border-amber-200 bg-amber-50 px-4 py-3 text-sm text-amber-800">
      <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" /> <span>{children}</span>
    </div>
  );
}

function QuartileTag({ row }) {
  if (!row.quartile) return <span className="text-xs text-slate-400">Not enough audits</span>;
  return (
    <span className={`rounded-full px-2.5 py-0.5 font-mono text-xs font-semibold ${QUARTILE_STYLE[row.quartile]}`}>
      Q{row.quartile}{row.bq ? " · BQ" : ""}
    </span>
  );
}

function AgentRow({ row }) {
  const repeat = row.bq && row.bq_last_month === true;
  return (
    <tr className={row.bq ? "bg-red-50/40" : ""} data-testid={`bq-row-${row.agent_id}`}>
      <td className="p-3 font-mono text-xs text-slate-500">{row.rank ?? "-"}</td>
      <td className="p-3">
        <div className="font-semibold text-slate-900">{row.agent_name || row.agent_id}</div>
        <div className="font-mono text-[11px] text-slate-400">{row.agent_id}</div>
      </td>
      <td className="p-3 text-right font-mono text-sm">{row.audits}</td>
      <td className={`p-3 text-right font-mono text-sm font-semibold ${scoreColor(row.average)}`}>{Number(row.average).toFixed(2)}%</td>
      <td className="p-3 text-right font-mono text-sm">{row.fatal || ""}</td>
      <td className="p-3"><QuartileTag row={row} /></td>
      <td className="p-3 text-xs">
        {repeat && <span className="rounded-full bg-red-600 px-2 py-0.5 font-semibold text-white" data-testid={`bq-repeat-${row.agent_id}`}>BQ 2 months running</span>}
        {!repeat && row.bq_last_month === true && <span className="text-slate-500">Was BQ</span>}
      </td>
    </tr>
  );
}

function downloadCsv(report) {
  const blob = new Blob(["\uFEFF" + reportCsv(report)], { type: "text/csv;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `bq-${report.form_id}-${report.month}.csv`;
  a.click();
  URL.revokeObjectURL(url);
}

function StatusLine({ report, canManage, freezing, onFreeze }) {
  if (report.frozen) {
    return (
      <span className="inline-flex items-center gap-1.5 text-sm text-slate-600" data-testid="bq-frozen">
        <Lock className="h-4 w-4 text-[#1B3F94]" /> Frozen {fmtDate(report.taken_at)} by {report.taken_by_name}. Later rescoring does not change this list.
      </span>
    );
  }
  return (
    <span className="inline-flex flex-wrap items-center gap-3 text-sm text-slate-600" data-testid="bq-live">
      {report.complete_month ? "Live figures: they change if audits are rescored or disputed." : "This month is still running: the list will change."}
      {canManage && report.complete_month && (
        <Button size="sm" variant="outline" onClick={onFreeze} disabled={freezing} data-testid="bq-freeze-btn" className="gap-1.5">
          {freezing ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Snowflake className="h-3.5 w-3.5" />} Freeze {monthLabel(report.month)}
        </Button>
      )}
    </span>
  );
}

function ReportNotices({ report }) {
  const teamEmpty = report.scope === "team" && report.agents.length === 0;
  return (
    <>
      {report.scope === "team" && !teamEmpty && <Notice testId="bq-team-scope">Showing your team only. Ranks and the cut-off are across the whole process.</Notice>}
      {teamEmpty && <Notice testId="bq-team-empty">No agents are linked to you as team lead yet. An admin can set team leads on Users &amp; Roles.</Notice>}
      {!report.enough_agents && <Notice testId="bq-not-enough">Fewer than {report.min_agents} agents have {report.min_audits} or more audits this month, so no quartiles are worked out.</Notice>}
      {report.unlinked_audits > 0 && <Notice testId="bq-unlinked">{report.unlinked_audits === 1 ? "1 audit is" : `${report.unlinked_audits} audits are`} not linked to an agent account and left out. Check the Agent ID on those audits.</Notice>}
      {report.truncated && <Notice testId="bq-truncated">This month has too many audits to read at once; the figures cover the first 20,000.</Notice>}
    </>
  );
}

function ReportTable({ rows }) {
  if (rows.length === 0) return <Empty text="No agents to show for this month." testId="bq-empty" />;
  return (
    <div className="card-surface overflow-x-auto">
      <table className="w-full text-left text-sm" data-testid="bq-table">
        <thead className="border-b border-slate-200 bg-slate-50 text-xs uppercase tracking-wider text-slate-500">
          <tr>
            <th className="p-3">Rank</th><th className="p-3">Agent</th><th className="p-3 text-right">Audits</th>
            <th className="p-3 text-right">Average</th><th className="p-3 text-right">Fatal</th><th className="p-3">Quartile</th><th className="p-3">Last month</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-slate-100">{rows.map((r) => <AgentRow key={r.agent_id} row={r} />)}</tbody>
      </table>
    </div>
  );
}

export default function Performance() {
  const api = useApi();
  const { canViewPerformance, canManagePerformance } = useMe();
  const [forms, setForms] = useState([]);
  const [formId, setFormId] = useState("");
  const [month, setMonth] = useState(defaultMonth());
  const [bqOnly, setBqOnly] = useState(false);
  const [report, setReport] = useState(null);
  const [loading, setLoading] = useState(false);
  const [freezing, setFreezing] = useState(false);

  useEffect(() => {
    if (!canViewPerformance) return;
    api.get("/qa-forms").then((r) => {
      setForms(r.data || []);
      if (r.data?.length) setFormId((f) => f || r.data[0].id);
    }).catch((e) => toast.error(errMsg(e)));
  }, [api, canViewPerformance]);

  const load = useCallback(async () => {
    if (!formId || !month) return;
    setLoading(true);
    try {
      const r = await api.get("/performance/bq", { params: { form_id: formId, month } });
      setReport(r.data);
    } catch (e) {
      setReport(null);
      toast.error(errMsg(e));
    } finally {
      setLoading(false);
    }
  }, [api, formId, month]);

  useEffect(() => { load(); }, [load]);

  const freeze = async () => {
    setFreezing(true);
    try {
      await api.post("/performance/bq/snapshots", { form_id: formId, month });
      toast.success(`${monthLabel(month)} frozen`);
      load();
    } catch (e) {
      toast.error(errMsg(e));
    } finally {
      setFreezing(false);
    }
  };

  const rows = useMemo(() => (report?.agents || []).filter((a) => !bqOnly || a.bq), [report, bqOnly]);
  if (!canViewPerformance) return <p className="p-8 text-slate-500">Managers and team leads only.</p>;
  const notRanked = (report?.agents || []).filter((a) => !a.rank).length;

  return (
    <div className="space-y-6">
      <PageHeader eyebrow="Agent performance" title="Bottom Quartile (BQ)"
        desc={`Agents ranked by average QA score for one process and month (India time). Agents need ${report?.min_audits ?? 5} or more audits to be ranked; the lowest 25% are BQ.`}>
        <Button variant="outline" onClick={load} disabled={loading} className="gap-1.5" data-testid="bq-refresh"><RefreshCw className="h-4 w-4" /> Refresh</Button>
        {report && <Button variant="outline" onClick={() => downloadCsv(report)} className="gap-1.5" data-testid="bq-export"><Download className="h-4 w-4" /> Export CSV</Button>}
      </PageHeader>

      <div className="card-surface flex flex-wrap items-end gap-4 p-4">
        <label className="block w-72 space-y-1.5"><span className="label-mono">Process</span>
          <NativeSelect testId="bq-form" value={formId} onChange={setFormId} options={forms.map((f) => ({ value: f.id, label: f.name || f.id }))} />
        </label>
        <label className="block space-y-1.5"><span className="label-mono">Month</span>
          <input type="month" data-testid="bq-month" value={month} max={currentMonth()} onChange={(e) => e.target.value && setMonth(e.target.value)}
            className="h-9 rounded-md border border-input bg-[#F4F6FB] px-3 text-sm" />
        </label>
        <label className="flex h-9 items-center gap-2 text-sm text-slate-600">
          <input type="checkbox" checked={bqOnly} onChange={(e) => setBqOnly(e.target.checked)} data-testid="bq-only" /> BQ agents only
        </label>
      </div>

      {loading && !report && <div className="label-mono p-4">Working out the ranking…</div>}
      {report && (
        <>
          <StatusLine report={report} canManage={canManagePerformance} freezing={freezing} onFreeze={freeze} />
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-4">
            <Tile label="Agents ranked" value={report.ranked} testId="bq-ranked" />
            <Tile label="In BQ" value={report.bq_count} tone="text-red-600" testId="bq-count" />
            <Tile label="BQ cut-off" value={report.cutoff === null || report.cutoff === undefined ? "-" : `${Number(report.cutoff).toFixed(2)}%`} testId="bq-cutoff" />
            <Tile label="Not enough audits" value={notRanked} tone="text-slate-500" testId="bq-not-ranked" />
          </div>
          <ReportNotices report={report} />
          <ReportTable rows={rows} />
        </>
      )}
    </div>
  );
}
