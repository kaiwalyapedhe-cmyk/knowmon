import { ArrowDown, ArrowUp, Plus, RotateCcw, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { NativeSelect } from "@/components/common";
import { fieldsForForm } from "@/components/GenericAuditFormModal";

const DEFAULT_SECTION_A_FIELDS = [
  { key: "client_name", label: "Client / Process", type: "text", placeholder: "Any Client / Process", required: false },
  { key: "Emp Code", label: "Emp Code", type: "text", placeholder: "EMP001", required: false },
  { key: "CadenceCX Id", label: "CadenceCX ID", type: "text", placeholder: "401908", required: false },
  { key: "Agentid", label: "Agent ID", type: "text", placeholder: "agent@company.com", required: true },
  { key: "Agentname", label: "Agent Name", type: "text", placeholder: "Agent Full Name", required: true },
];

export const SCORING_PRESETS = {
  yes_no_na: "Yes:100, No:0, NA:na",
  pass_fail_na: "Pass:100, Fail:0, NA:na",
  scale_1_5: "5:100, 4:80, 3:60, 2:40, 1:20, NA:na",
};

export function buildDefaultSections(form) {
  if (Array.isArray(form?.sections) && form.sections.length > 0 && form.sections[0]?.kind) {
    return form.sections;
  }
  const secA = {
    id: "sec-a",
    title: "Section A — Agent & Client Details",
    kind: "metadata",
    fields: DEFAULT_SECTION_A_FIELDS.map((f) => ({ ...f })),
  };
  const secB = {
    id: "sec-b",
    title: "Section B — Interaction & Case Metadata",
    kind: "metadata",
    fields: fieldsForForm(form).map((f) => ({
      key: f.key,
      label: f.label,
      type: f.type || "text",
      options: f.options || [],
      placeholder: f.placeholder || "",
      required: Boolean(f.required),
    })),
  };
  const criteria = Array.isArray(form?.criteria) ? form.criteria : [];
  const groups = new Map();
  criteria.forEach((c, idx) => {
    const secName = (c.section || "").trim() || `Section ${String.fromCharCode(67 + (idx % 3))}`;
    if (!groups.has(secName)) groups.set(secName, []);
    groups.get(secName).push({
      id: c.id || `q-${idx}`,
      domain: (c.domain || "").trim() || (c.auto_fail ? "Compliance" : "Quality"),
      parameter: (c.parameter || "").trim() || c.name || `Criterion ${idx + 1}`,
      question: c.description || c.name || `Question ${idx + 1}`,
      weight: Number(c.weight || 1),
      auto_fail: Boolean(c.auto_fail),
      scoring_options: c.scoring_options || SCORING_PRESETS.yes_no_na,
      reasons: Array.isArray(c.reasons) ? c.reasons : [],
    });
  });
  if (groups.size === 0) {
    groups.set("Section C", [
      {
        id: `q-${Date.now()}`,
        domain: "Quality",
        parameter: "Core Check",
        question: "Followed standard operating procedure",
        weight: 1,
        auto_fail: false,
        scoring_options: SCORING_PRESETS.yes_no_na,
        reasons: [],
      },
    ]);
  }
  const scoringSections = Array.from(groups.entries()).map(([title, questions], idx) => ({
    id: `sec-score-${idx}`,
    title,
    kind: "scoring",
    questions,
  }));
  return [secA, secB, ...scoringSections];
}

function moveItem(arr, index, delta) {
  const target = index + delta;
  if (target < 0 || target >= arr.length) return arr;
  const copy = [...arr];
  const [item] = copy.splice(index, 1);
  copy.splice(target, 0, item);
  return copy;
}

export default function FormSectionsBuilder({ sections, onChange, formMeta }) {
  const updateSection = (idx, patch) => {
    onChange(sections.map((s, i) => (i === idx ? { ...s, ...patch } : s)));
  };

  const addSection = (kind) => {
    const nextChar = String.fromCharCode(65 + sections.length);
    if (kind === "metadata") {
      onChange([
        ...sections,
        {
          id: `sec-meta-${Date.now()}`,
          title: `Section ${nextChar} — Custom Details`,
          kind: "metadata",
          fields: [{ key: `field_${Date.now()}`, label: "New Field", type: "text", placeholder: "", required: false }],
        },
      ]);
    } else {
      onChange([
        ...sections,
        {
          id: `sec-score-${Date.now()}`,
          title: `Section ${nextChar}`,
          kind: "scoring",
          questions: [
            {
              id: `q-${Date.now()}`,
              domain: "Quality",
              parameter: "New Parameter",
              question: "Evaluation Question",
              weight: 1,
              auto_fail: false,
              scoring_options: SCORING_PRESETS.yes_no_na,
              reasons: [],
            },
          ],
        },
      ]);
    }
  };

  return (
    <div className="space-y-3 border-t border-slate-100 pt-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="label-mono">Full Form Layout Builder (Sections, Fields &amp; Questions)</div>
          <p className="text-[11px] text-slate-400">
            Add, rename, reorder, or delete any Section, Metadata Field, or Scoring Question.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button type="button" size="sm" variant="outline" onClick={() => addSection("metadata")}>
            <Plus className="mr-1 h-3.5 w-3.5" /> Add Metadata Section
          </Button>
          <Button type="button" size="sm" variant="outline" onClick={() => addSection("scoring")}>
            <Plus className="mr-1 h-3.5 w-3.5" /> Add Scoring Section
          </Button>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            className="text-xs text-slate-500"
            onClick={() => onChange(buildDefaultSections({ ...formMeta, sections: [] }))}
          >
            <RotateCcw className="mr-1 h-3 w-3" /> Reset Preset
          </Button>
        </div>
      </div>

      <div className="space-y-3 max-h-[420px] overflow-y-auto pr-1">
        {sections.map((sec, sIdx) => (
          <div key={sec.id || sIdx} className="rounded-lg border border-slate-200 bg-slate-50/70 p-3 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 flex-1 min-w-[220px]">
                <span className="text-[10px] font-bold uppercase px-2 py-0.5 rounded bg-[#1B3F94]/10 text-[#1B3F94]">
                  {sec.kind}
                </span>
                <Input
                  className="h-8 text-xs font-semibold bg-white"
                  value={sec.title}
                  onChange={(e) => updateSection(sIdx, { title: e.target.value })}
                  placeholder="Section Title"
                />
              </div>
              <div className="flex items-center gap-1">
                <Button type="button" size="icon" variant="ghost" className="h-7 w-7" onClick={() => onChange(moveItem(sections, sIdx, -1))} disabled={sIdx === 0}>
                  <ArrowUp className="h-3.5 w-3.5" />
                </Button>
                <Button type="button" size="icon" variant="ghost" className="h-7 w-7" onClick={() => onChange(moveItem(sections, sIdx, 1))} disabled={sIdx === sections.length - 1}>
                  <ArrowDown className="h-3.5 w-3.5" />
                </Button>
                <Button
                  type="button"
                  size="icon"
                  variant="ghost"
                  className="h-7 w-7 text-slate-400 hover:text-red-600"
                  onClick={() => onChange(sections.filter((_, j) => j !== sIdx))}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </Button>
              </div>
            </div>

            {sec.kind === "metadata" ? (
              <div className="space-y-2">
                {(sec.fields || []).map((fld, fIdx) => (
                  <div key={fld.key || fIdx} className="grid grid-cols-12 gap-1.5 items-center bg-white p-2 rounded border border-slate-200">
                    <Input
                      className="col-span-3 h-7 text-xs"
                      placeholder="Label"
                      value={fld.label || ""}
                      onChange={(e) => {
                        const val = e.target.value;
                        const next = sec.fields.map((x, j) =>
                          j === fIdx ? { ...x, label: val, key: x.key?.startsWith("field_") ? val.trim() || x.key : x.key } : x,
                        );
                        updateSection(sIdx, { fields: next });
                      }}
                    />
                    <NativeSelect
                      value={fld.type || "text"}
                      onChange={(v) => {
                        const next = sec.fields.map((x, j) => {
                          if (j !== fIdx) return x;
                          const needsOpts = ["select", "radio", "checkboxes"].includes(v);
                          const needsGrid = ["mc_grid", "tick_grid"].includes(v);
                          return {
                            ...x,
                            type: v,
                            options: needsOpts ? (x.options?.length ? x.options : ["Option 1", "Option 2"]) : [],
                            rows: needsGrid ? (x.rows?.length ? x.rows : ["Row 1", "Row 2"]) : x.rows,
                            columns: needsGrid ? (x.columns?.length ? x.columns : ["Col 1", "Col 2", "Col 3"]) : x.columns,
                            scale_max: v === "linear_scale" || v === "rating" ? (x.scale_max || 5) : x.scale_max,
                          };
                        });
                        updateSection(sIdx, { fields: next });
                      }}
                      options={[
                        { value: "text", label: "Short answer" },
                        { value: "textarea", label: "Paragraph" },
                        { value: "radio", label: "Multiple choice" },
                        { value: "checkboxes", label: "Checkboxes" },
                        { value: "select", label: "Drop-down" },
                        { value: "file", label: "File upload" },
                        { value: "linear_scale", label: "Linear scale (1-5)" },
                        { value: "rating", label: "Rating (Stars)" },
                        { value: "mc_grid", label: "Multiple-choice grid" },
                        { value: "tick_grid", label: "Tick box grid" },
                        { value: "date", label: "Date" },
                        { value: "time", label: "Time" },
                        { value: "number", label: "Number" },
                      ]}
                      className="col-span-2 h-7 text-xs"
                    />
                    <Input
                      className="col-span-3 h-7 text-xs"
                      placeholder={
                        ["select", "radio", "checkboxes"].includes(fld.type)
                          ? "Options: A, B, C"
                          : ["mc_grid", "tick_grid"].includes(fld.type)
                            ? "Rows | Cols (e.g. R1, R2 | C1, C2)"
                            : fld.type === "linear_scale" || fld.type === "rating"
                              ? "Max (e.g. 5 or 10)"
                              : fld.type === "file"
                                ? "Accept (e.g. .pdf,.png,.mp3)"
                                : "Placeholder"
                      }
                      value={
                        ["select", "radio", "checkboxes"].includes(fld.type)
                          ? (Array.isArray(fld.options) ? fld.options.join(", ") : "")
                          : ["mc_grid", "tick_grid"].includes(fld.type)
                            ? `${(fld.rows || ["Row 1", "Row 2"]).join(", ")} | ${(fld.columns || ["Col 1", "Col 2"]).join(", ")}`
                            : fld.type === "linear_scale" || fld.type === "rating"
                              ? String(fld.scale_max || 5)
                              : fld.placeholder || ""
                      }
                      onChange={(e) => {
                        const val = e.target.value;
                        const next = sec.fields.map((x, j) => {
                          if (j !== fIdx) return x;
                          if (["select", "radio", "checkboxes"].includes(x.type)) {
                            return { ...x, options: val.split(",").map((o) => o.trim()).filter(Boolean) };
                          }
                          if (["mc_grid", "tick_grid"].includes(x.type)) {
                            const [rPart = "", cPart = ""] = val.split("|");
                            return {
                              ...x,
                              rows: rPart.split(",").map((o) => o.trim()).filter(Boolean),
                              columns: cPart.split(",").map((o) => o.trim()).filter(Boolean),
                            };
                          }
                          if (x.type === "linear_scale" || x.type === "rating") {
                            return { ...x, scale_max: Math.max(2, Math.min(10, Number(val) || 5)) };
                          }
                          return { ...x, placeholder: val };
                        });
                        updateSection(sIdx, { fields: next });
                      }}
                    />
                    <label className="col-span-2 flex items-center gap-1 text-[11px] text-slate-600 cursor-pointer">
                      <Switch
                        checked={Boolean(fld.required)}
                        onCheckedChange={(v) => {
                          const next = sec.fields.map((x, j) => (j === fIdx ? { ...x, required: v } : x));
                          updateSection(sIdx, { fields: next });
                        }}
                        className="scale-75"
                      />
                      Req
                    </label>
                    <div className="col-span-2 flex justify-end gap-0.5">
                      <Button type="button" size="icon" variant="ghost" className="h-6 w-6" onClick={() => updateSection(sIdx, { fields: moveItem(sec.fields, fIdx, -1) })}>
                        <ArrowUp className="h-3 w-3" />
                      </Button>
                      <Button type="button" size="icon" variant="ghost" className="h-6 w-6" onClick={() => updateSection(sIdx, { fields: moveItem(sec.fields, fIdx, 1) })}>
                        <ArrowDown className="h-3 w-3" />
                      </Button>
                      <Button
                        type="button"
                        size="icon"
                        variant="ghost"
                        className="h-6 w-6 text-slate-400 hover:text-red-500"
                        onClick={() => updateSection(sIdx, { fields: sec.fields.filter((_, j) => j !== fIdx) })}
                      >
                        <Trash2 className="h-3 w-3" />
                      </Button>
                    </div>
                  </div>
                ))}
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  className="h-7 text-xs text-[#1B3F94]"
                  onClick={() =>
                    updateSection(sIdx, {
                      fields: [...(sec.fields || []), { key: `field_${Date.now()}`, label: "", type: "text", placeholder: "", required: false }],
                    })
                  }
                >
                  <Plus className="mr-1 h-3 w-3" /> Add Field
                </Button>
              </div>
            ) : (
              <div className="space-y-2">
                {(sec.questions || []).map((q, qIdx) => (
                  <div key={q.id || qIdx} className="grid grid-cols-12 gap-1.5 items-center bg-white p-2 rounded border border-slate-200">
                    <Input
                      className="col-span-2 h-7 text-xs"
                      placeholder="Domain"
                      value={q.domain || ""}
                      onChange={(e) => {
                        const next = sec.questions.map((x, j) => (j === qIdx ? { ...x, domain: e.target.value } : x));
                        updateSection(sIdx, { questions: next });
                      }}
                    />
                    <Input
                      className="col-span-2 h-7 text-xs"
                      placeholder="Parameter"
                      value={q.parameter || ""}
                      onChange={(e) => {
                        const next = sec.questions.map((x, j) => (j === qIdx ? { ...x, parameter: e.target.value } : x));
                        updateSection(sIdx, { questions: next });
                      }}
                    />
                    <Input
                      className="col-span-4 h-7 text-xs"
                      placeholder="Question"
                      value={q.question || ""}
                      onChange={(e) => {
                        const next = sec.questions.map((x, j) => (j === qIdx ? { ...x, question: e.target.value } : x));
                        updateSection(sIdx, { questions: next });
                      }}
                    />
                    <Input
                      className="col-span-1 h-7 text-xs text-center font-mono"
                      type="number"
                      min="0.5"
                      step="0.5"
                      value={q.weight ?? 1}
                      onChange={(e) => {
                        const next = sec.questions.map((x, j) => (j === qIdx ? { ...x, weight: Number(e.target.value) } : x));
                        updateSection(sIdx, { questions: next });
                      }}
                    />
                    <label className="col-span-1 flex items-center gap-1 text-[10px] font-semibold text-red-700 cursor-pointer">
                      <Switch
                        checked={Boolean(q.auto_fail)}
                        onCheckedChange={(v) => {
                          const next = sec.questions.map((x, j) => (j === qIdx ? { ...x, auto_fail: v } : x));
                          updateSection(sIdx, { questions: next });
                        }}
                        className="scale-75"
                      />
                      Fatal
                    </label>
                    <div className="col-span-2 flex justify-end gap-0.5">
                      <Button type="button" size="icon" variant="ghost" className="h-6 w-6" onClick={() => updateSection(sIdx, { questions: moveItem(sec.questions, qIdx, -1) })}>
                        <ArrowUp className="h-3 w-3" />
                      </Button>
                      <Button type="button" size="icon" variant="ghost" className="h-6 w-6" onClick={() => updateSection(sIdx, { questions: moveItem(sec.questions, qIdx, 1) })}>
                        <ArrowDown className="h-3 w-3" />
                      </Button>
                      <Button
                        type="button"
                        size="icon"
                        variant="ghost"
                        className="h-6 w-6 text-slate-400 hover:text-red-500"
                        onClick={() => updateSection(sIdx, { questions: sec.questions.filter((_, j) => j !== qIdx) })}
                      >
                        <Trash2 className="h-3 w-3" />
                      </Button>
                    </div>
                    <Input
                      className="col-span-6 h-7 text-[11px] font-mono bg-slate-50"
                      placeholder="Scoring Options (e.g. Yes:100, No:0, NA:na)"
                      value={q.scoring_options || SCORING_PRESETS.yes_no_na}
                      onChange={(e) => {
                        const next = sec.questions.map((x, j) => (j === qIdx ? { ...x, scoring_options: e.target.value } : x));
                        updateSection(sIdx, { questions: next });
                      }}
                    />
                    <Input
                      className="col-span-6 h-7 text-[11px] bg-slate-50"
                      placeholder="Custom Reasons (comma-separated)"
                      value={Array.isArray(q.reasons) ? q.reasons.join(", ") : ""}
                      onChange={(e) => {
                        const reasons = e.target.value.split(",").map((r) => r.trim()).filter(Boolean);
                        const next = sec.questions.map((x, j) => (j === qIdx ? { ...x, reasons } : x));
                        updateSection(sIdx, { questions: next });
                      }}
                    />
                  </div>
                ))}
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  className="h-7 text-xs text-[#1B3F94]"
                  onClick={() =>
                    updateSection(sIdx, {
                      questions: [
                        ...(sec.questions || []),
                        {
                          id: `q-${Date.now()}`,
                          domain: "Quality",
                          parameter: "",
                          question: "",
                          weight: 1,
                          auto_fail: false,
                          scoring_options: SCORING_PRESETS.yes_no_na,
                          reasons: [],
                        },
                      ],
                    })
                  }
                >
                  <Plus className="mr-1 h-3 w-3" /> Add Question
                </Button>
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
