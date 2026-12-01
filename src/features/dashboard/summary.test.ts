import { describe, expect, it } from "vitest";

import type { Site } from "@/lib/api";

import { attentionReason, summarize } from "./summary";

function site(name: string, overrides: Partial<Site> = {}): Site {
  return {
    id: name,
    name,
    connectionStatus: "connected",
    updatesCount: 0,
    lastHealth: null,
    needsAttention: null,
    ...overrides,
  } as Site;
}

const health = (level: string) => ({ level, reasons: [], pages: [], checkedAt: "" });

/** A seeded fleet, as the database would hold it. */
const FLEET = [
  site("Bakery", { lastHealth: health("ok"), updatesCount: 3 }),
  site("Clinic", { lastHealth: health("ok") }),
  site("Dentist", { lastHealth: health("warn"), updatesCount: 1 }),
  site("Florist", { lastHealth: health("fail"), updatesCount: 2 }),
  site("Gym", { lastHealth: health("ok"), needsAttention: "interrupted" }),
  site("Hotel", { connectionStatus: "error" }),
  site("Inn", { connectionStatus: "pending" }),
  site("Jeweller", { lastHealth: health("fail"), needsAttention: "broken" }),
];

describe("the dashboard summary", () => {
  it("counts health, updates and the sites that have them", () => {
    const summary = summarize(FLEET);
    expect(summary.health).toEqual({ ok: 3, warn: 1, fail: 2, unknown: 2 });
    expect(summary.updates).toBe(6);
    expect(summary.sitesWithUpdates).toBe(3);
  });

  it("lists the sites that want a look, most urgent first", () => {
    expect(summarize(FLEET).attention.map((entry) => entry.name)).toEqual([
      "Jeweller",
      "Gym",
      "Florist",
      "Hotel",
      "Dentist",
    ]);
    expect(attentionReason(FLEET[0] as Site)).toBeNull();
    expect(attentionReason(FLEET[6] as Site)).toBeNull();
  });

  it("is all zeros for no sites", () => {
    expect(summarize([])).toEqual({
      health: { ok: 0, warn: 0, fail: 0, unknown: 0 },
      updates: 0,
      sitesWithUpdates: 0,
      attention: [],
    });
  });
});
