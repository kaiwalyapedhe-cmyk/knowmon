import { currentMonth, defaultMonth, previousMonth, reportCsv } from "./bq";

describe("bq helpers", () => {
  test("months follow India time", () => {
    expect(currentMonth(new Date("2026-11-30T19:00:00Z"))).toBe("2026-12");
    expect(currentMonth(new Date("2026-11-30T18:00:00Z"))).toBe("2026-11");
    expect(previousMonth("2026-01")).toBe("2025-12");
    expect(defaultMonth(new Date("2026-12-05T06:00:00Z"))).toBe("2026-11");
  });

  test("CSV quotes cells and defuses formulas", () => {
    const csv = reportCsv({ agents: [
      { rank: 1, agent_name: '=HYPERLINK("x")', agent_id: "u1", audits: 6, average: 91.5, fatal: 0, quartile: 1, bq: false, bq_last_month: null },
      { rank: null, agent_name: "New, Agent", agent_id: "u2", audits: 2, average: 40, fatal: 1, quartile: null, bq: false },
    ] });
    const lines = csv.split("\r\n");
    expect(lines).toHaveLength(3);
    expect(lines[1]).toContain(`"'=HYPERLINK(""x"")"`);
    expect(lines[2]).toContain('"New, Agent"');
    expect(lines[2]).toContain('"Not enough audits"');
  });
});
