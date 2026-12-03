import { useEffect, useMemo, useState } from "react";
import { ChevronDown, ChevronRight, Loader2, Printer, Save } from "lucide-react";
import { toast } from "sonner";
import { useApi, errMsg } from "@/lib/api";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

export const VOICE_SECTION_B_FIELDS = [
  { key: "Call Date", label: "Call Date", type: "text", placeholder: "YYYY-MM-DD" },
  { key: "Call Time", label: "Call Time", type: "text", placeholder: "HH:MM:SS" },
  { key: "Call ID", label: "Call / Recording ID", type: "text" },
  { key: "Customer Phone", label: "Customer Phone / ANI", type: "text" },
  { key: "Queue", label: "Queue / Skill", type: "text" },
  { key: "Call Duration", label: "Call Duration", type: "text", placeholder: "00:05:30" },
  { key: "Issue Category", label: "Issue Category", type: "text" },
  { key: "Disposition", label: "Call Disposition", type: "text" },
  { key: "Observations", label: "Call Observations", type: "text" },
  { key: "Ldap Location", label: "Site / Location", type: "text" },
  { key: "Ztp", label: "ZTP", type: "select", options: ["No", "Yes"] },
];

export const CHAT_SECTION_B_FIELDS = [
  { key: "Interaction Date", label: "Interaction Date", type: "text", placeholder: "YYYY-MM-DD" },
  { key: "Interaction Time", label: "Interaction Time", type: "text", placeholder: "HH:MM:SS" },
  { key: "Chat Ticket Id", label: "Ticket / Thread ID", type: "text" },
  { key: "Channel Source", label: "Sub-Channel", type: "select", options: ["Chat", "Email", "WhatsApp"] },
  { key: "Customer Contact", label: "Customer Email / Handle", type: "text" },
  { key: "Queue", label: "Queue", type: "text" },
  { key: "Issue Category", label: "Issue Category", type: "text" },
  { key: "Issue Sub Category", label: "Sub-Category", type: "text" },
  { key: "Observations", label: "Observations", type: "text" },
  { key: "Ldap Location", label: "Location", type: "text" },
  { key: "Ztp", label: "ZTP", type: "select", options: ["No", "Yes"] },
];

export const INSTORE_SECTION_B_FIELDS = [
  { key: "Visit Date", label: "Visit Date", type: "text", placeholder: "YYYY-MM-DD" },
  { key: "Visit Time", label: "Visit Time", type: "text", placeholder: "HH:MM:SS" },
  { key: "Store Code", label: "Store / Branch Code", type: "text" },
  { key: "Order Id", label: "Receipt / Order ID", type: "text" },
  { key: "Issue Category", label: "Issue Category", type: "text" },
  { key: "Observations", label: "Observations", type: "text" },
  { key: "Ldap Location", label: "City / Location", type: "text" },
  { key: "Ztp", label: "ZTP", type: "select", options: ["No", "Yes"] },
];

export const DEFAULT_SECTION_B_FIELDS = [
  { key: "Escalation Date", label: "Escalation / Interaction Date", type: "text", placeholder: "YYYY-MM-DD" },
  { key: "Escalation Time", label: "Escalation / Interaction Time", type: "text", placeholder: "HH:MM:SS" },
  { key: "Order Id", label: "Order / Reference ID", type: "text" },
  { key: "Ews Flagged On Onesupport", label: "EWS Flagged", type: "select", options: ["No", "Yes", "NA"] },
  { key: "Scope", label: "Scope", type: "text" },
  { key: "Issue Category", label: "Issue Category", type: "text" },
  { key: "Issue Sub Sub Category", label: "Issue Sub-Category", type: "text" },
  { key: "Acpt", label: "ACPT", type: "text" },
  { key: "L2 Reason", label: "L2 Reason", type: "text" },
  { key: "Reason Categorisation", label: "Reason Categorisation", type: "text" },
  { key: "Cpt Opportunity", label: "CPT Opportunity", type: "text" },
  { key: "Observations", label: "Observations", type: "text" },
  { key: "Chat Ticket Id", label: "Chat / Ticket ID", type: "text" },
  { key: "Escalation Type", label: "Escalation Type", type: "text" },
  { key: "Ldap Id", label: "LDAP ID", type: "text" },
  { key: "Ldap Name", label: "LDAP Name", type: "text" },
  { key: "Ldap Location", label: "Location", type: "text" },
  { key: "Ztp", label: "ZTP", type: "select", options: ["No", "Yes"] },
];

export function fieldsForForm(form) {
  if (Array.isArray(form?.section_b_fields) && form.section_b_fields.length > 0) {
    return form.section_b_fields;
  }
  const ch = String(form?.channel || "").toLowerCase();
  if (ch === "voice") return VOICE_SECTION_B_FIELDS;
  if (ch === "chat") return CHAT_SECTION_B_FIELDS;
  if (ch === "in_store") return INSTORE_SECTION_B_FIELDS;
  return DEFAULT_SECTION_B_FIELDS;
}

const DEFAULT_REASONS = ["None selected", "SOP Gap", "Process Error", "Communication Gap", "Compliance Breach", "Tool / System Issue", "Other"];

function buildInitialRows(form, existingAudit) {
  const savedAnswers = Array.isArray(existingAudit?.section_answers) ? existingAudit.section_answers : [];
  if (savedAnswers.length > 0) {
    return savedAnswers.map((r, i) => ({
      id: r.id || `row-${i}`,
      section: r.section || "Section C",
      domain: r.domain || "General",
      parameter: r.parameter || "Standard",
      question: r.question || `Question ${i + 1}`,
      weight: Number(r.weight || 1),
      auto_fail: Boolean(r.auto_fail),
      reasons: Array.isArray(r.reasons) && r.reasons.length ? r.reasons : DEFAULT_REASONS,
      option: r.option || "NA",
      reason: r.reason || "None selected",
      remarks: r.remarks || "",
    }));
  }

  const configuredSections = Array.isArray(form?.sections) && form.sections.length > 0 ? form.sections : null;
  if (configuredSections) {
    return configuredSections.map((r, i) => ({
      id: r.id || `sec-${i}`,
      section: r.section || `Section ${String.fromCharCode(67 + Math.min(i, 4))}`,
      domain: r.domain || "General",
      parameter: r.parameter || "Standard",
      question: r.question || r.name || `Question ${i + 1}`,
      weight: Number(r.weight || 1),
      auto_fail: Boolean(r.auto_fail),
      reasons: Array.isArray(r.reasons) && r.reasons.length ? r.reasons : DEFAULT_REASONS,
      option: "NA",
      reason: "None selected",
      remarks: "",
    }));
  }

  const criteria = Array.isArray(form?.criteria) ? form.criteria : [];
  if (criteria.length > 0) {
    return criteria.map((c, i) => {
      const legacyOpt = existingAudit?.[`NA${i + 1}`];
      const legacyReason = existingAudit?.[`Q${i + 1}-Reason`];
      const legacyRemarks = existingAudit?.[`Q${i + 1}-Remarks`];
      const customReasons = Array.isArray(c.reasons) && c.reasons.length ? ["None selected", ...c.reasons] : DEFAULT_REASONS;
      return {
        id: c.id || `c-${i}`,
        section: (c.section || "").trim() || `Section ${String.fromCharCode(67 + (i % 3))}`,
        domain: (c.domain || "").trim() || (c.auto_fail ? "Compliance" : "Quality"),
        parameter: (c.parameter || "").trim() || c.name || `Criterion ${i + 1}`,
        question: c.description || c.name || `Question ${i + 1}`,
        weight: Number(c.weight || 1),
        auto_fail: Boolean(c.auto_fail),
        reasons: customReasons,
        option: legacyOpt || "NA",
        reason: legacyReason || "None selected",
        remarks: legacyRemarks || "",
      };
    });
  }

  return ["Section C", "Section D", "Section E"].map((sec, i) => ({
    id: `default-${i}`,
    section: sec,
    domain: "General",
    parameter: "Core Check",
    question: `Evaluation Check ${i + 1}`,
    weight: 1,
    auto_fail: false,
    reasons: DEFAULT_REASONS,
    option: "NA",
    reason: "None selected",
    remarks: "",
  }));
}

function SectionBox({ title, defaultOpen = true, children }) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className="rounded-xl border border-amber-500/40 bg-white overflow-hidden">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="w-full flex items-center gap-1.5 px-4 py-2.5 bg-slate-50/80 border-b border-slate-200 text-left text-sm font-bold text-[#16357F] hover:bg-slate-100/80"
      >
        <span>{title}</span>
        {open ? <ChevronDown className="h-4 w-4 text-slate-500" /> : <ChevronRight className="h-4 w-4 text-slate-500" />}
      </button>
      {open && <div className="p-4">{children}</div>}
    </div>
  );
}

export default function GenericAuditFormModal({
  open,
  onClose,
  forms = [],
  initialFormId = "",
  existingAudit = null,
  onSaved,
}) {
  const api = useApi();
  const [people, setPeople] = useState([]);
  const [selectedFormId, setSelectedFormId] = useState(
    existingAudit?.["Form Id"] || initialFormId || forms[0]?.id || "GENERIC_FORM",
  );
  const activeForm = useMemo(
    () =>
      forms.find(
        (f) => f.id === selectedFormId || f.form_id === selectedFormId || f.process_name === selectedFormId || f.name === selectedFormId,
      ) || forms[0] || { id: selectedFormId, name: selectedFormId, process_name: selectedFormId, client_name: "" },
    [forms, selectedFormId],
  );

  useEffect(() => {
    api.get("/people").then((r) => setPeople(Array.isArray(r.data) ? r.data : [])).catch(() => {});
  }, [api]);

  const [sectionA, setSectionA] = useState({
    empCode: existingAudit?.["Emp Code"] || "",
    cadenceId: existingAudit?.["CadenceCX Id"] || existingAudit?.["cadencecx_id"] || "",
    agentId: existingAudit?.["Agentid"] || "",
    agentName: existingAudit?.["Agentname"] || "",
    clientName: existingAudit?.["client_name"] || activeForm?.client_name || "",
  });

  const sectionBFields = useMemo(() => fieldsForForm(activeForm), [activeForm]);

  const [sectionB, setSectionB] = useState(() => {
    const init = {};
    const savedB = existingAudit?.section_b || {};
    fieldsForForm(activeForm).forEach((f) => {
      init[f.key] = savedB[f.key] ?? existingAudit?.[f.key] ?? (f.type === "select" && f.options?.[0] ? f.options[0] : "");
    });
    return init;
  });

  const [rows, setRows] = useState(() => buildInitialRows(activeForm, existingAudit));
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!existingAudit) {
      setRows(buildInitialRows(activeForm, null));
      setSectionA((prev) => ({ ...prev, clientName: activeForm?.client_name || prev.clientName }));
      const nextB = {};
      fieldsForForm(activeForm).forEach((f) => {
        nextB[f.key] = f.type === "select" && f.options?.[0] ? f.options[0] : "";
      });
      setSectionB(nextB);
    }
  }, [activeForm, existingAudit]);

  const metrics = useMemo(() => {
    let scorable = 0;
    let scoring = 0;
    let fatalCount = 0;
    const domainMap = new Map();
    for (const r of rows) {
      const w = Number(r.weight || 1);
      const dom = r.domain || "General";
      if (!domainMap.has(dom)) domainMap.set(dom, { scorable: 0, scoring: 0 });
      const d = domainMap.get(dom);
      if (r.option === "Yes") {
        scorable += w;
        scoring += w;
        d.scorable += w;
        d.scoring += w;
      } else if (r.option === "No") {
        scorable += w;
        d.scorable += w;
        if (r.auto_fail) fatalCount += 1;
      }
    }
    const ztpYes = String(sectionB["Ztp"] || "").toLowerCase() === "yes";
    const rawPct = scorable > 0 ? (scoring / scorable) * 100 : 0;
    const auditScore = fatalCount > 0 || ztpYes ? 0 : Number(rawPct.toFixed(2));
    const domainBreakdown = Array.from(domainMap.entries()).map(([domain, val]) => ({
      domain,
      scorable: Number(val.scorable.toFixed(2)),
      scoring: Number(val.scoring.toFixed(2)),
      pct: val.scorable > 0 ? Number(((val.scoring / val.scorable) * 100).toFixed(2)) : 0,
    }));
    return {
      scorable: Number(scorable.toFixed(2)),
      scoring: Number(scoring.toFixed(2)),
      auditScore,
      fatalCount,
      ztpYes,
      domainBreakdown,
    };
  }, [rows, sectionB]);

  const groupedSections = useMemo(() => {
    const groups = new Map();
    rows.forEach((r, idx) => {
      const sec = r.section || "Section C";
      if (!groups.has(sec)) groups.set(sec, []);
      groups.get(sec).push({ ...r, _idx: idx });
    });
    return Array.from(groups.entries());
  }, [rows]);

  const updateRow = (idx, patch) => {
    setRows((prev) => prev.map((r, i) => (i === idx ? { ...r, ...patch } : r)));
  };

  const handleSelectAgent = (userId) => {
    const person = people.find((p) => p.user_id === userId);
    if (!person) return;
    setSectionA((prev) => ({
      ...prev,
      agentId: person.email || person.user_id || prev.agentId,
      agentName: person.name || prev.agentName,
      empCode: person.emp_code || prev.empCode,
    }));
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      const formId = activeForm?.form_id || activeForm?.id || selectedFormId || "GENERIC_FORM";
      const processName = activeForm?.process_name || activeForm?.name || formId;
      const payload = {
        "Form Id": formId,
        process_name: processName,
        client_name: sectionA.clientName || activeForm?.client_name || "",
        "Audit Score": String(metrics.auditScore),
        "Scorable Value": String(metrics.scorable),
        "Scoring Value": String(metrics.scoring),
        "Fatal Count": String(metrics.fatalCount),
        "Fatal Status": metrics.fatalCount > 0 || metrics.ztpYes ? "Yes" : "No",
        "Emp Code": sectionA.empCode,
        "CadenceCX Id": sectionA.cadenceId,
        Agentid: sectionA.agentId,
        Agentname: sectionA.agentName,
        ...sectionB,
        section_b: sectionB,
        section_answers: rows,
        domain_scores: metrics.domainBreakdown,
      };
      rows.slice(0, 3).forEach((r, i) => {
        payload[`NA${i + 1}`] = r.option;
        payload[`Q${i + 1}-Reason`] = r.reason;
        payload[`Q${i + 1}-Remarks`] = r.remarks;
      });

      if (existingAudit?.["Audit Id"] || existingAudit?.id) {
        const aid = existingAudit["Audit Id"] || existingAudit.id;
        await api.put(`/qa-ops/audits/${encodeURIComponent(aid)}`, payload);
        toast.success(`Audit ${aid} updated`);
      } else {
        const res = await api.post("/qa-ops/audits", payload);
        toast.success(`Audit ${res.data?.["Audit Id"] || res.data?.id} created`);
      }
      if (onSaved) onSaved();
      onClose();
    } catch (e) {
      toast.error(errMsg(e) || "Failed to save audit");
    } finally {
      setSaving(false);
    }
  };

  const formTitle = `${activeForm?.process_name || activeForm?.name || "GENERIC"} (${activeForm?.form_id || activeForm?.id || "FORM"})`;

  return (
    <Dialog open={open} onOpenChange={(v) => !v && onClose()}>
      <DialogContent className="max-w-5xl max-h-[92vh] overflow-y-auto bg-slate-50 p-6 print:max-h-none print:overflow-visible print:bg-white">
        <DialogHeader className="flex flex-row items-center justify-between gap-4 border-b border-slate-200 pb-4">
          <div>
            <DialogTitle className="text-xl font-extrabold tracking-tight text-slate-900">
              AUDIT FORM - {formTitle}
            </DialogTitle>
            <p className="text-xs text-slate-500 mt-1">
              Generic configurable QA Audit Form usable across any client or process.
            </p>
          </div>
          <div className="flex items-center gap-2 print:hidden">
            {forms.length > 0 && !existingAudit && (
              <Select value={selectedFormId} onValueChange={setSelectedFormId}>
                <SelectTrigger className="w-56 h-9 bg-white text-xs">
                  <SelectValue placeholder="Select Client / Process Form" />
                </SelectTrigger>
                <SelectContent>
                  {forms.map((f) => (
                    <SelectItem key={f.id} value={f.id}>
                      {f.client_name ? `[${f.client_name}] ` : ""}{f.process_name || f.name} ({f.form_id || f.id})
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            )}
            <Button variant="outline" size="sm" onClick={() => window.print()} title="Print / Save PDF">
              <Printer className="h-3.5 w-3.5 mr-1.5" /> Print
            </Button>
            <Button variant="outline" size="sm" onClick={onClose} className="border-amber-500/60 text-slate-700">
              Back
            </Button>
          </div>
        </DialogHeader>

        <div className="space-y-4 mt-2">
          {/* AUDIT DETAILS SUMMARY */}
          <SectionBox title="Audit Details">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4 items-start">
              <div className="rounded-md border border-slate-200 overflow-hidden text-xs">
                <div className="bg-slate-100 px-3 py-2 font-bold text-slate-800 border-b border-slate-200">Audit Details</div>
                <div className="grid grid-cols-2 items-center border-b border-slate-200 px-3 py-1.5">
                  <span className="font-medium text-slate-600">Audit Score:</span>
                  <Input readOnly value={metrics.auditScore.toFixed(2)} className="h-7 bg-slate-50 font-mono font-bold text-right" />
                </div>
                <div className="grid grid-cols-2 items-center border-b border-slate-200 px-3 py-1.5">
                  <span className="font-medium text-slate-600">Scorable Value:</span>
                  <Input readOnly value={metrics.scorable.toFixed(2)} className="h-7 bg-slate-50 font-mono text-right" />
                </div>
                <div className="grid grid-cols-2 items-center px-3 py-1.5">
                  <span className="font-medium text-slate-600">Scoring Value:</span>
                  <Input readOnly value={metrics.scoring.toFixed(2)} className="h-7 bg-slate-50 font-mono text-right" />
                </div>
              </div>

              {metrics.domainBreakdown.length > 0 && (
                <div className="rounded-md border border-slate-200 overflow-hidden text-xs">
                  <div className="bg-slate-100 px-3 py-2 font-bold text-slate-800 border-b border-slate-200">Domain-wise Breakdown</div>
                  <div className="divide-y divide-slate-200 bg-white">
                    {metrics.domainBreakdown.map((d) => (
                      <div key={d.domain} className="flex items-center justify-between px-3 py-1.5">
                        <span className="font-medium text-slate-700">{d.domain}</span>
                        <span className="font-mono text-slate-600">
                          {d.scoring}/{d.scorable} (<strong>{d.pct.toFixed(1)}%</strong>)
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </SectionBox>

          {/* SECTION A */}
          <SectionBox title="Section A — Agent & Client Details">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs">
              {people.length > 0 && (
                <div className="grid grid-cols-3 items-center gap-2 md:col-span-2 print:hidden">
                  <span className="font-semibold text-slate-700">Lookup Agent</span>
                  <Select onValueChange={handleSelectAgent}>
                    <SelectTrigger className="col-span-2 h-8 text-xs bg-white">
                      <SelectValue placeholder="Select agent from Users / AD directory (optional)" />
                    </SelectTrigger>
                    <SelectContent>
                      {people.map((p) => (
                        <SelectItem key={p.user_id} value={p.user_id}>
                          {p.name} ({p.email || p.user_id})
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
              )}
              <div className="grid grid-cols-3 items-center gap-2">
                <span className="font-semibold text-slate-700">Client / Process</span>
                <Input
                  className="col-span-2 h-8 text-xs"
                  placeholder="Any Client / Process"
                  value={sectionA.clientName}
                  onChange={(e) => setSectionA({ ...sectionA, clientName: e.target.value })}
                />
              </div>
              <div className="grid grid-cols-3 items-center gap-2">
                <span className="font-semibold text-slate-700">Emp Code</span>
                <Input
                  className="col-span-2 h-8 text-xs"
                  placeholder="EMP001"
                  value={sectionA.empCode}
                  onChange={(e) => setSectionA({ ...sectionA, empCode: e.target.value })}
                />
              </div>
              <div className="grid grid-cols-3 items-center gap-2">
                <span className="font-semibold text-slate-700">CadenceCX ID</span>
                <Input
                  className="col-span-2 h-8 text-xs font-mono"
                  placeholder="401908"
                  value={sectionA.cadenceId}
                  onChange={(e) => setSectionA({ ...sectionA, cadenceId: e.target.value })}
                />
              </div>
              <div className="grid grid-cols-3 items-center gap-2">
                <span className="font-semibold text-slate-700">Agent ID</span>
                <Input
                  className="col-span-2 h-8 text-xs"
                  placeholder="agent@company.com"
                  value={sectionA.agentId}
                  onChange={(e) => setSectionA({ ...sectionA, agentId: e.target.value })}
                />
              </div>
              <div className="grid grid-cols-3 items-center gap-2">
                <span className="font-semibold text-slate-700">Agent Name</span>
                <Input
                  className="col-span-2 h-8 text-xs"
                  placeholder="Agent Full Name"
                  value={sectionA.agentName}
                  onChange={(e) => setSectionA({ ...sectionA, agentName: e.target.value })}
                />
              </div>
            </div>
          </SectionBox>

          {/* SECTION B */}
          <SectionBox title="Section B — Interaction & Case Metadata">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs">
              {sectionBFields.map((field) => (
                <div key={field.key} className="grid grid-cols-3 items-center gap-2">
                  <span className="font-semibold text-slate-700 break-words">{field.label}</span>
                  {field.type === "select" && Array.isArray(field.options) ? (
                    <Select
                      value={sectionB[field.key] || field.options[0]}
                      onValueChange={(v) => setSectionB((prev) => ({ ...prev, [field.key]: v }))}
                    >
                      <SelectTrigger className="col-span-2 h-8 text-xs bg-white">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        {field.options.map((opt) => (
                          <SelectItem key={opt} value={opt}>{opt}</SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  ) : (
                    <Input
                      className="col-span-2 h-8 text-xs"
                      placeholder={field.placeholder || ""}
                      value={sectionB[field.key] || ""}
                      onChange={(e) => setSectionB((prev) => ({ ...prev, [field.key]: e.target.value }))}
                    />
                  )}
                </div>
              ))}
            </div>
          </SectionBox>

          {/* SECTIONS C, D, E ... */}
          {groupedSections.map(([sectionName, sectionRows]) => (
            <SectionBox key={sectionName} title={sectionName}>
              <div className="overflow-x-auto border border-slate-200 rounded-md">
                <table className="w-full text-xs text-left">
                  <thead className="bg-slate-100 text-slate-700 font-bold border-b border-slate-200">
                    <tr>
                      <th className="py-2 px-3">Domain</th>
                      <th className="py-2 px-3">Parameter</th>
                      <th className="py-2 px-3">Questions</th>
                      <th className="py-2 px-3 w-28">Options</th>
                      <th className="py-2 px-3 w-40">Reason</th>
                      <th className="py-2 px-3 w-44">Remarks</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-200 bg-white">
                    {sectionRows.map((r) => (
                      <tr key={r.id}>
                        <td className="py-2 px-3 font-medium text-slate-700">{r.domain}</td>
                        <td className="py-2 px-3 text-slate-700">
                          {r.parameter}
                          {r.auto_fail && <span className="ml-1.5 text-[10px] font-bold text-red-600">(FATAL)</span>}
                        </td>
                        <td className="py-2 px-3 text-slate-600">{r.question}</td>
                        <td className="py-2 px-3">
                          <Select value={r.option} onValueChange={(v) => updateRow(r._idx, { option: v })}>
                            <SelectTrigger className="h-7 text-xs">
                              <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                              <SelectItem value="Yes">Yes</SelectItem>
                              <SelectItem value="No">No</SelectItem>
                              <SelectItem value="NA">NA</SelectItem>
                            </SelectContent>
                          </Select>
                        </td>
                        <td className="py-2 px-3">
                          <Select value={r.reason} onValueChange={(v) => updateRow(r._idx, { reason: v })}>
                            <SelectTrigger className="h-7 text-xs">
                              <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                              {(r.reasons || DEFAULT_REASONS).map((opt) => (
                                <SelectItem key={opt} value={opt}>{opt}</SelectItem>
                              ))}
                            </SelectContent>
                          </Select>
                        </td>
                        <td className="py-2 px-3">
                          <Input
                            className="h-7 text-xs"
                            placeholder="Remarks..."
                            value={r.remarks}
                            onChange={(e) => updateRow(r._idx, { remarks: e.target.value })}
                          />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </SectionBox>
          ))}
        </div>

        <div className="flex justify-end gap-2 pt-4 border-t border-slate-200 mt-4 print:hidden">
          <Button variant="outline" onClick={onClose} disabled={saving}>Back</Button>
          <Button onClick={handleSave} disabled={saving} className="bg-[#16357F] hover:bg-[#10265c] text-white">
            {saving ? <Loader2 className="h-4 w-4 mr-2 animate-spin" /> : <Save className="h-4 w-4 mr-2" />}
            {existingAudit ? "Update Audit" : "Submit Audit"}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
