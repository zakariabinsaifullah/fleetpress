import { describe, expect, it } from "vitest";

import { displayUrl, formatClock, formatDateTime, formatDuration, formatRelative } from "./format";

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

describe("formatDuration", () => {
  it("says how long something took", () => {
    expect(formatDuration("2026-12-01T10:00:00Z", "2026-12-01T10:00:41Z", "en")).toBe("41 sec");
    expect(formatDuration("2026-12-01T10:00:00Z", "2026-12-01T10:02:05Z", "en")).toBe("2 min 5 sec");
    expect(formatDuration("2026-12-01T10:00:00Z", "2026-12-01T10:03:00Z", "en")).toBe("3 min");
    expect(formatDuration("2026-12-01T10:00:00Z", "2026-12-01T11:30:00Z", "en")).toBe("1 hr 30 min");
    expect(formatDuration("2026-12-01T10:00:00Z", "2026-12-01T10:00:41Z", "bn")).toMatch(/৪১/);
    expect(formatDuration("bad", "2026-12-01T10:00:41Z", "en")).toBeNull();
  });
});

describe("formatClock", () => {
  it("shows a 24-hour time", () => {
    expect(formatClock("2026-12-01T10:05:09", "en")).toBe("10:05:09");
    expect(formatClock("bad", "en")).toBe("bad");
  });
});
