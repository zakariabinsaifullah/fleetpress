import { describe, expect, it } from "vitest";

import { displayUrl, formatDateTime, formatRelative } from "./format";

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

describe("formatRelative", () => {
  const now = new Date("2026-12-01T12:00:00.000Z");
  it("says how long ago in the given language", () => {
    expect(formatRelative("2026-12-01T10:00:00.000Z", "en", now)).toBe("2 hours ago");
    expect(formatRelative("2026-11-30T12:00:00.000Z", "en", now)).toBe("yesterday");
    expect(formatRelative("2026-12-01T11:59:30.000Z", "en", now)).toBe("30 seconds ago");
    expect(formatRelative("2026-12-01T10:00:00.000Z", "bn", now)).toMatch(/২/);
    expect(formatRelative("not a date", "en", now)).toBe("not a date");
  });
});
