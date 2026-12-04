import { answersProblem, computeMetrics, isBlank, parseScoringOptions } from "./auditScore";

const row = (id, option, extra = {}) => ({
  id, option, parameter: id, domain: "Quality", weight: 1, auto_fail: false,
  parsedOptions: parseScoringOptions(extra.scoring_options), ...extra,
});

describe("audit score preview", () => {
  test("parses options with and without percentages", () => {
    expect(parseScoringOptions("Pass, Fail, 4:80, NA")).toEqual([
      { label: "Pass", pct: 100, isNa: false },
      { label: "Fail", pct: 0, isNa: false },
      { label: "4", pct: 80, isNa: false },
      { label: "NA", pct: 0, isNa: true },
    ]);
  });

  // Same case as `weights_and_na_answers_follow_the_form_definition` on the server.
  test("weights answers and leaves NA out", () => {
    const m = computeMetrics([
      row("a", "No"),
      row("b", "4", { weight: 3, scoring_options: "5:100, 4:80, 1:20, NA:na" }),
      row("c", "NA", { weight: 2, auto_fail: true }),
    ], "No");
    expect(m).toMatchObject({ auditScore: 60, scorable: 4, scoring: 2.4, fatalCount: 0 });
  });

  test("a fatal answer or ZTP zeroes the score", () => {
    expect(computeMetrics([row("a", "Yes"), row("b", "No", { auto_fail: true })], "No").auditScore).toBe(0);
    expect(computeMetrics([row("a", "Yes")], "Yes").auditScore).toBe(0);
  });

  test("an untouched form cannot be submitted, a ZTP breach can", () => {
    const rows = [row("a", "NA"), row("b", "NA")];
    expect(answersProblem(rows, computeMetrics(rows, "No"))).toMatch(/every answer is NA/);
    expect(answersProblem(rows, computeMetrics(rows, "Yes"))).toBe("");
    const unknown = [row("a", "Maybe")];
    expect(answersProblem(unknown, computeMetrics(unknown, "No"))).toMatch(/Choose an answer/);
  });

  test("required fields understand lists, grids and files", () => {
    [null, undefined, "", "  ", false, [], {}, { r1: [] }].forEach((v) => expect(isBlank(v)).toBe(true));
    ["x", 0, 3, true, ["a"], { r1: "c1" }, { name: "a.pdf" }].forEach((v) => expect(isBlank(v)).toBe(false));
  });
});
