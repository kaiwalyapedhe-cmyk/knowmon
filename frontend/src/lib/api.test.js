import { errMsg } from "./api";

describe("api helpers", () => {
  test("errMsg extracts response detail or falls back to message", () => {
    expect(errMsg({ response: { data: { detail: "Forbidden" } } })).toBe("Forbidden");
    expect(errMsg(new Error("Network error"))).toBe("Network error");
    expect(errMsg({})).toBe("Something went wrong");
  });
});
