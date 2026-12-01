import { describe, expect, it } from "vitest";

import type { Site } from "@/lib/api";

import { expiringCertificates, staleSites } from "./expiry";

const now = new Date("2026-12-01T12:00:00Z");
const site = (id: string, extra: Partial<Site>): Site =>
  ({ id, name: id, connectionStatus: "connected", lastCheckedAt: null, lastHealth: null, ...extra }) as Site;

describe("staleness and expiry", () => {
  it("flags connected sites not checked for over 7 days, or never", () => {
    const sites = [
      site("fresh", { lastCheckedAt: "2026-11-28T12:00:00Z" }),
      site("old", { lastCheckedAt: "2026-11-20T12:00:00Z" }),
      site("never", {}),
      site("pending", { connectionStatus: "pending" }),
    ];
    expect(staleSites(sites, now).map((s) => s.id)).toEqual(["old", "never"]);
  });

  it("flags certificates within 21 days, expired ones first", () => {
    const health = (date: string) => ({ certificateExpiresAt: date });
    const sites = [
      site("fine", { lastHealth: health("2027-03-01T00:00:00Z") }),
      site("soon", { lastHealth: health("2026-12-15T12:00:00Z") }),
      site("expired", { lastHealth: health("2026-11-25T12:00:00Z") }),
      site("http", {}),
    ];
    expect(expiringCertificates(sites, now).map((e) => [e.site.id, e.daysLeft])).toEqual([
      ["expired", -6],
      ["soon", 14],
    ]);
  });
});
