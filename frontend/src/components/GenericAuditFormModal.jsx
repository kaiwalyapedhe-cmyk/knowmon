import { useEffect, useMemo, useState } from "react";
import { ChevronDown, ChevronRight, Loader2, Printer, Save, Star } from "lucide-react";
import { toast } from "sonner";
import { useApi, errMsg } from "@/lib/api";
import { answersProblem, computeMetrics, isBlank, parseScoringOptions, questionWeight } from "@/lib/auditScore";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

export const VOICE_SECTION_B_FIELDS = [
  { key: "Call Date", label: "Call Date", type: "date" },
  { key: "Call Time", label: "Call Time", type: "time" },
  { key: "Call ID", label: "Call / Recording ID", type: "text" },
  { key: "Customer Phone", label: "Customer Phone / ANI", type: "text" },
  { key: "Queue", label: "Queue / Skill", type: "text" },
  { key: "Call Duration", label: "Call Duration", type: "text", placeholder: "00:05:30" },
  { key: "Issue Category", label: "Issue Category", type: "text" },
  { key: "Disposition", label: "Call Disposition", type: "text" },
  { key: "Observations", label: "Call Observations", type: "textarea" },
  { key: "Ldap Location", label: "Site / Location", type: "text" },
  { key: "Ztp", label: "ZTP", type: "select", options: ["No", "Yes"] },
];

export const CHAT_SECTION_B_FIELDS = [
  { key: "Interaction Date", label: "Interaction Date", type: "date" },
  { key: "Interaction Time", label: "Interaction Time", type: "time" },
  { key: "Chat Ticket Id", label: "Ticket / Thread ID", type: "text" },
  { key: "Channel Source", label: "Sub-Channel", type: "select", options: ["Chat", "Email", "WhatsApp"] },
  { key: "Customer Contact", label: "Customer Email / Handle", type: "text" },
  { key: "Queue", label: "Queue", type: "text" },
  { key: "Issue Category", label: "Issue Category", type: "text" },
  { key: "Issue Sub Category", label: "Sub-Category", type: "text" },
  { key: "Observations", label: "Observations", type: "textarea" },
  { key: "Ldap Location", label: "Location", type: "text" },
  { key: "Ztp", label: "ZTP", type: "select", options: ["No", "Yes"] },
];

export const INSTORE_SECTION_B_FIELDS = [
  { key: "Visit Date", label: "Visit Date", type: "date" },
  { key: "Visit Time", label: "Visit Time", type: "time" },
  { key: "Store Code", label: "Store / Branch Code", type: "text" },
  { key: "Order Id", label: "Receipt / Order ID", type: "text" },
  { key: "Issue Category", label: "Issue Category", type: "text" },
  { key: "Observations", label: "Observations", type: "textarea" },
  { key: "Ldap Location", label: "City / Location", type: "text" },
  { key: "Ztp", label: "ZTP", type: "select", options: ["No", "Yes"] },
];

export const DEFAULT_SECTION_B_FIELDS = [
  { key: "Escalation Date", label: "Escalation / Interaction Date", type: "date" },
  { key: "Escalation Time", label: "Escalation / Interaction Time", type: "time" },
  { key: "Order Id", label: "Order / Reference ID", type: "text" },
  { key: "Ews Flagged On Onesupport", label: "EWS Flagged", type: "select", options: ["No", "Yes", "NA"] },
  { key: "Scope", label: "Scope", type: "text" },
  { key: "Issue Category", label: "Issue Category", type: "text" },
  { key: "Issue Sub Sub Category", label: "Issue Sub-Category", type: "text" },
  { key: "Acpt", label: "ACPT", type: "text" },
  { key: "L2 Reason", label: "L2 Reason", type: "text" },
  { key: "Reason Categorisation", label: "Reason Categorisation", type: "text" },
  { key: "Cpt Opportunity", label: "CPT Opportunity", type: "text" },
  { key: "Observations", label: "Observations", type: "textarea" },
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

const MAX_ATTACHMENT_BYTES = 25 * 1024 * 1024;

const DEFAULT_REASONS = ["None selected", "SOP Gap", "Process Error", "Communication Gap", "Compliance Breach", "Tool / System Issue", "Other"];

function resolveSections(form) {
  if (Array.isArray(form?.sections) && form.sections.length > 0 && form.sections[0]?.kind) {
    return form.sections;
  }
  const secA = {
    id: "sec-a",
    title: "Section A — Agent & Client Details",
    kind: "metadata",
    fields: [
      { key: "client_name", label: "Client / Process", type: "text", placeholder: "Any Client / Process" },
      { key: "Emp Code", label: "Emp Code", type: "text", placeholder: "EMP001" },
      { key: "CadenceCX Id", label: "CadenceCX ID", type: "text", placeholder: "401908" },
      { key: "Agentid", label: "Agent ID", type: "text", placeholder: "agent@company.com" },
      { key: "Agentname", label: "Agent Name", type: "text", placeholder: "Agent Full Name" },
    ],
  };
  const secB = {
    id: "sec-b",
    title: "Section B — Interaction & Case Metadata",
    kind: "metadata",
    fields: fieldsForForm(form),
  };
  const criteria = Array.isArray(form?.criteria) ? form.criteria : [];
  const groups = new Map();
  criteria.forEach((c, i) => {
    const secName = (c.section || "").trim() || `Section ${String.fromCharCode(67 + (i % 3))}`;
    if (!groups.has(secName)) groups.set(secName, []);
    groups.get(secName).push({
      id: c.id || `c-${i}`,
      domain: (c.domain || "").trim() || (c.auto_fail ? "Compliance" : "Quality"),
      parameter: (c.parameter || "").trim() || c.name || `Criterion ${i + 1}`,
      question: c.description || c.name || `Question ${i + 1}`,
      weight: Number(c.weight || 1),
      auto_fail: Boolean(c.auto_fail),
      scoring_options: c.scoring_options || "Yes:100, No:0, NA:na",
      reasons: Array.isArray(c.reasons) ? c.reasons : [],
    });
  });
  if (groups.size === 0) {
    groups.set("Section C", [
      { id: "default-0", domain: "General", parameter: "Core Check", question: "Evaluation Check 1", weight: 1, auto_fail: false, scoring_options: "Yes:100, No:0, NA:na", reasons: [] },
    ]);
  }
  const scoringSecs = Array.from(groups.entries()).map(([title, questions], i) => ({
    id: `sec-score-${i}`,
    title,
    kind: "scoring",
    questions,
  }));
  return [secA, secB, ...scoringSecs];
}

function buildInitialAnswers(sections, existingAudit) {
  const saved = Array.isArray(existingAudit?.section_answers) ? existingAudit.section_answers : [];
  const savedById = new Map(saved.map((r) => [r.id, r]));
  const rows = [];
  let legacyIdx = 0;
  for (const sec of sections) {
    if (sec.kind !== "scoring") continue;
    for (const q of sec.questions || []) {
      legacyIdx += 1;
      const prev = savedById.get(q.id);
      const opts = parseScoringOptions(q.scoring_options);
      const defaultOpt = opts.find((o) => o.isNa)?.label || opts[0]?.label || "NA";
      // Imported audits keep raw values in NA1..NA3 that are not always one of the options.
      const imported = opts.find((o) => o.label === existingAudit?.[`NA${legacyIdx}`])?.label;
      const customReasons = Array.isArray(q.reasons) && q.reasons.length ? ["None selected", ...q.reasons] : DEFAULT_REASONS;
      rows.push({
        id: q.id,
        section: sec.title,
        domain: q.domain || "General",
        parameter: q.parameter || "Standard",
        question: q.question || "Question",
        weight: questionWeight(q.weight),
        auto_fail: Boolean(q.auto_fail),
        scoring_options: q.scoring_options || "Yes:100, No:0, NA:na",
        parsedOptions: opts,
        reasons: customReasons,
        option: prev?.option ?? imported ?? defaultOpt,
        reason: prev?.reason ?? existingAudit?.[`Q${legacyIdx}-Reason`] ?? "None selected",
        remarks: prev?.remarks ?? existingAudit?.[`Q${legacyIdx}-Remarks`] ?? "",
      });
    }
  }
  return rows;
}

function renderMetadataControl(field, value, onChange, onDownload) {
  const opts = Array.isArray(field.options) && field.options.length > 0 ? field.options : ["Option 1", "Option 2"];
  const scaleMax = Math.max(2, Math.min(10, Number(field.scale_max) || 5));

  switch (field.type) {
    case "select":
      return (
        <Select value={String(value || opts[0])} onValueChange={onChange}>
          <SelectTrigger className="col-span-2 h-8 text-xs bg-white">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {opts.map((opt) => (
              <SelectItem key={opt} value={opt}>{opt}</SelectItem>
            ))}
          </SelectContent>
        </Select>
      );
    case "radio":
      return (
        <div className="col-span-2 flex flex-wrap gap-3 py-1">
          {opts.map((opt) => (
            <label key={opt} className="inline-flex items-center gap-1.5 cursor-pointer text-slate-700">
              <input
                type="radio"
                name={`radio-${field.key}`}
                checked={value === opt}
                onChange={() => onChange(opt)}
                className="h-3.5 w-3.5 text-[#1B3F94]"
              />
              <span>{opt}</span>
            </label>
          ))}
        </div>
      );
    case "checkboxes": {
      const selected = Array.isArray(value) ? value : [];
      const toggle = (opt) =>
        onChange(selected.includes(opt) ? selected.filter((x) => x !== opt) : [...selected, opt]);
      return (
        <div className="col-span-2 flex flex-wrap gap-3 py-1">
          {opts.map((opt) => (
            <label key={opt} className="inline-flex items-center gap-1.5 cursor-pointer text-slate-700">
              <input
                type="checkbox"
                checked={selected.includes(opt)}
                onChange={() => toggle(opt)}
                className="h-3.5 w-3.5 rounded border-slate-300"
              />
              <span>{opt}</span>
            </label>
          ))}
        </div>
      );
    }
    case "linear_scale":
      return (
        <div className="col-span-2 flex flex-wrap items-center gap-2 py-1">
          {Array.from({ length: scaleMax }, (_, idx) => idx + 1).map((n) => (
            <button
              key={n}
              type="button"
              onClick={() => onChange(n)}
              className={`h-7 w-7 rounded-full border text-xs font-semibold transition-colors ${
                Number(value) === n
                  ? "bg-[#16357F] text-white border-[#16357F]"
                  : "bg-white text-slate-700 border-slate-300 hover:border-[#16357F]"
              }`}
            >
              {n}
            </button>
          ))}
        </div>
      );
    case "rating":
      return (
        <div className="col-span-2 flex items-center gap-1 py-1">
          {Array.from({ length: scaleMax }, (_, idx) => idx + 1).map((n) => {
            const active = Number(value) >= n;
            return (
              <button key={n} type="button" onClick={() => onChange(n)} className="p-0.5">
                <Star className={`h-5 w-5 ${active ? "fill-amber-400 text-amber-400" : "text-slate-300"}`} />
              </button>
            );
          })}
          {Number(value) > 0 && <span className="ml-1.5 text-[11px] font-mono text-slate-500">{value}/{scaleMax}</span>}
        </div>
      );
    case "mc_grid":
    case "tick_grid": {
      const gridRows = Array.isArray(field.rows) && field.rows.length ? field.rows : ["Row 1", "Row 2"];
      const gridCols = Array.isArray(field.columns) && field.columns.length ? field.columns : ["Col 1", "Col 2", "Col 3"];
      const gridVal = value && typeof value === "object" && !Array.isArray(value) ? value : {};
      const isTick = field.type === "tick_grid";
      return (
        <div className="col-span-2 overflow-x-auto border border-slate-200 rounded bg-white">
          <table className="w-full text-[11px]">
            <thead className="bg-slate-50 border-b border-slate-200">
              <tr>
                <th className="p-1.5 text-left" />
                {gridCols.map((c) => (
                  <th key={c} className="p-1.5 text-center font-semibold text-slate-600">{c}</th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {gridRows.map((r) => (
                <tr key={r}>
                  <td className="p-1.5 font-medium text-slate-700">{r}</td>
                  {gridCols.map((c) => {
                    const checked = isTick ? Array.isArray(gridVal[r]) && gridVal[r].includes(c) : gridVal[r] === c;
                    return (
                      <td key={c} className="p-1.5 text-center">
                        <input
                          type={isTick ? "checkbox" : "radio"}
                          name={`grid-${field.key}-${r}`}
                          checked={checked}
                          onChange={() => {
                            if (isTick) {
                              const cur = Array.isArray(gridVal[r]) ? gridVal[r] : [];
                              const nextR = cur.includes(c) ? cur.filter((x) => x !== c) : [...cur, c];
                              onChange({ ...gridVal, [r]: nextR });
                            } else {
                              onChange({ ...gridVal, [r]: c });
                            }
                          }}
                        />
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
    }
    case "file":
      return (
        <div className="col-span-2 flex flex-col gap-1">
          <Input
            type="file"
            accept={field.placeholder || undefined}
            className="h-8 text-xs bg-white"
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (!file) return;
              if (file.size > MAX_ATTACHMENT_BYTES) {
                toast.error("Attachments must be under 25 MB");
                e.target.value = "";
                return;
              }
              // Uploaded on submit, so cancelling the form leaves nothing behind.
              onChange({ name: file.name, size: file.size, file });
            }}
          />
          {value?.file && <span className="text-[11px] text-slate-500 font-mono">Will be uploaded: {value.name}</span>}
          {value?.file_id && (
            <button type="button" onClick={() => onDownload(value)} className="self-start text-[11px] font-mono text-[#1B3F94] underline" data-testid={`attachment-${value.file_id}`}>
              Download {value.name}
            </button>
          )}
          {value?.name && !value.file && !value.file_id && (
            <span className="text-[11px] text-red-600">{value.name} was never uploaded. Choose the file again.</span>
          )}
        </div>
      );
    case "textarea":
      return (
        <textarea
          rows={2}
          className="col-span-2 rounded-md border border-slate-200 bg-white px-2.5 py-1.5 text-xs focus:outline-none focus:ring-2 focus:ring-[#1B3F94]"
          placeholder={field.placeholder || ""}
          value={String(value ?? "")}
          onChange={(e) => onChange(e.target.value)}
        />
      );
    case "checkbox":
      return (
        <div className="col-span-2 flex items-center">
          <input
            type="checkbox"
            checked={Boolean(value)}
            onChange={(e) => onChange(e.target.checked)}
            className="h-4 w-4 rounded border-slate-300"
          />
        </div>
      );
    default:
      return (
        <Input
          type={["number", "date", "time"].includes(field.type) ? field.type : "text"}
          className="col-span-2 h-8 text-xs"
          placeholder={field.placeholder || ""}
          value={String(value ?? "")}
          onChange={(e) => onChange(e.target.value)}
        />
      );
  }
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

  const sections = useMemo(() => resolveSections(activeForm), [activeForm]);

  useEffect(() => {
    api.get("/people").then((r) => setPeople(Array.isArray(r.data) ? r.data : [])).catch(() => {});
  }, [api]);

  const [metaValues, setMetaValues] = useState(() => {
    const init = {
      client_name: existingAudit?.["client_name"] || activeForm?.client_name || "",
      "Emp Code": existingAudit?.["Emp Code"] || "",
      "CadenceCX Id": existingAudit?.["CadenceCX Id"] || existingAudit?.["cadencecx_id"] || "",
      Agentid: existingAudit?.["Agentid"] || "",
      Agentname: existingAudit?.["Agentname"] || "",
    };
    const savedB = existingAudit?.section_b || {};
    for (const sec of sections) {
      if (sec.kind !== "metadata") continue;
      for (const fld of sec.fields || []) {
        if (init[fld.key] !== undefined && init[fld.key] !== "") continue;
        init[fld.key] =
          savedB[fld.key] ??
          existingAudit?.[fld.key] ??
          (fld.type === "checkbox" ? false : fld.type === "select" && fld.options?.[0] ? fld.options[0] : "");
      }
    }
    return init;
  });

  const [rows, setRows] = useState(() => buildInitialAnswers(sections, existingAudit));
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!existingAudit) {
      setRows(buildInitialAnswers(sections, null));
      setMetaValues((prev) => {
        const next = { ...prev, client_name: activeForm?.client_name || prev.client_name || "" };
        for (const sec of sections) {
          if (sec.kind !== "metadata") continue;
          for (const fld of sec.fields || []) {
            if (next[fld.key] === undefined) {
              next[fld.key] = fld.type === "checkbox" ? false : fld.type === "select" && fld.options?.[0] ? fld.options[0] : "";
            }
          }
        }
        return next;
      });
    }
  }, [activeForm, sections, existingAudit]);

  const metrics = useMemo(() => computeMetrics(rows, metaValues["Ztp"]), [rows, metaValues]);

  const updateRow = (id, patch) => {
    setRows((prev) => prev.map((r) => (r.id === id ? { ...r, ...patch } : r)));
  };

  const handleSelectAgent = (userId) => {
    const person = people.find((p) => p.user_id === userId);
    if (!person) return;
    setMetaValues((prev) => ({
      ...prev,
      Agentid: person.email || person.user_id || prev.Agentid,
      Agentname: person.name || prev.Agentname,
      "Emp Code": person.emp_code || prev["Emp Code"],
    }));
  };

  const downloadAttachment = async (attachment) => {
    try {
      const res = await api.get(`/qa-ops/audits/attachments/${attachment.file_id}`, { responseType: "blob" });
      const url = URL.createObjectURL(res.data);
      const link = document.createElement("a");
      link.href = url;
      link.download = attachment.name;
      link.click();
      URL.revokeObjectURL(url);
    } catch {
      toast.error("The attachment could not be downloaded");
    }
  };

  // Uploads newly chosen files and returns the field values with their stored references.
  const uploadAttachments = async () => {
    const uploaded = {};
    for (const [key, value] of Object.entries(metaValues)) {
      if (!value?.file) continue;
      const body = new FormData();
      body.append("file", value.file);
      const res = await api.post("/qa-ops/audits/attachments", body);
      uploaded[key] = res.data;
      // Remember it at once: a retry after a failed save must not upload it again.
      setMetaValues((prev) => ({ ...prev, [key]: res.data }));
    }
    return { ...metaValues, ...uploaded };
  };

  const handleSave = async () => {
    const fields = sections.filter((s) => s.kind === "metadata").flatMap((s) => s.fields || []);
    const missing = fields.find((f) => f.required && isBlank(metaValues[f.key]));
    const problem = missing ? `Please fill required field: ${missing.label}` : answersProblem(rows, metrics);
    if (problem) {
      toast.error(problem);
      return;
    }
    setSaving(true);
    try {
      const values = await uploadAttachments();
      const formId = activeForm?.form_id || activeForm?.id || selectedFormId || "GENERIC_FORM";
      const processName = activeForm?.process_name || activeForm?.name || formId;
      // The score itself is calculated by the server from these answers.
      const payload = {
        ...values,
        "Form Id": formId,
        process_name: processName,
        client_name: values.client_name || activeForm?.client_name || "",
        section_b: values,
        section_answers: rows.map(({ parsedOptions: _p, ...rest }) => rest),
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

          {/* DYNAMIC SECTIONS */}
          {sections.map((sec, sIdx) =>
            sec.kind === "metadata" ? (
              <SectionBox key={sec.id || sIdx} title={sec.title}>
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs">
                  {sIdx === 0 && people.length > 0 && (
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
                  {(sec.fields || []).map((field) => {
                    const isWide = ["mc_grid", "tick_grid", "textarea"].includes(field.type);
                    return (
                      <div key={field.key} className={`grid grid-cols-3 items-start gap-2 ${isWide ? "md:col-span-2" : ""}`}>
                        <span className="font-semibold text-slate-700 break-words pt-1.5">
                          {field.label}
                          {field.required && <span className="text-red-500 ml-0.5">*</span>}
                        </span>
                        {renderMetadataControl(
                          field,
                          metaValues[field.key],
                          (val) => setMetaValues((prev) => ({ ...prev, [field.key]: val })),
                          downloadAttachment,
                        )}
                      </div>
                    );
                  })}
                </div>
              </SectionBox>
            ) : (
              <SectionBox key={sec.id || sIdx} title={sec.title}>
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
                      {rows
                        .filter((r) => r.section === sec.title)
                        .map((r) => (
                          <tr key={r.id}>
                            <td className="py-2 px-3 font-medium text-slate-700">{r.domain}</td>
                            <td className="py-2 px-3 text-slate-700">
                              {r.parameter}
                              {r.auto_fail && <span className="ml-1.5 text-[10px] font-bold text-red-600">(FATAL)</span>}
                            </td>
                            <td className="py-2 px-3 text-slate-600">{r.question}</td>
                            <td className="py-2 px-3">
                              <Select value={r.option} onValueChange={(v) => updateRow(r.id, { option: v })}>
                                <SelectTrigger className="h-7 text-xs">
                                  <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                  {(r.parsedOptions || []).map((opt) => (
                                    <SelectItem key={opt.label} value={opt.label}>{opt.label}</SelectItem>
                                  ))}
                                </SelectContent>
                              </Select>
                            </td>
                            <td className="py-2 px-3">
                              <Select value={r.reason} onValueChange={(v) => updateRow(r.id, { reason: v })}>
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
                                onChange={(e) => updateRow(r.id, { remarks: e.target.value })}
                              />
                            </td>
                          </tr>
                        ))}
                    </tbody>
                  </table>
                </div>
              </SectionBox>
            ),
          )}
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
