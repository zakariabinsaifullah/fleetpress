import { describe, expect, it } from "vitest";

import { displayUrl, formatDateTime } from "./format";

describe("displayUrl", () => {
  it("drops the scheme only", () => {
    expect(displayUrl("https://example.com/blog")).toBe("example.com/blog");
    expect(displayUrl("http://localhost:8081")).toBe("localhost:8081");
  });
});

describe("formatDateTime", () => {
  it("formats in the given language and survives bad input", () => {
    expect(formatDateTime("2026-11-30T08:05:00.000Z", "en")).toMatch(/2026/);
    expect(formatDateTime("2026-11-30T08:05:00.000Z", "bn")).toMatch(/২০২৬/);
    expect(formatDateTime("not a date", "en")).toBe("not a date");
  });
});
