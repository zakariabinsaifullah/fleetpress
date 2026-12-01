import { describe, expect, it } from "vitest";

import type { Site } from "@/lib/api";

import {
  allTags,
  filterSites,
  healthLevel,
  needsAttention,
  NO_FILTER,
  parseTags,
  siteState,
  sortSites,
} from "./filter";

function site(overrides: Partial<Site>): Site {
  return {
    id: "id",
    name: "Site",
    url: "https://site.example",
    connectionMode: "ssh",
    connectionStatus: "pending",
    sshHost: null,
    sshPort: 22,
    sshUser: null,
    sshKeyId: null,
    wpPath: null,
    wpCliCmd: null,
    connectorKeyId: null,
    connectorSiteId: null,
    connectorVersion: null,
    connectorRouteStyle: null,
    tags: [],
    notes: "",
    extraCheckUrls: [],
    excludedSlugs: [],
    capabilities: null,
    inventory: null,
    inventoryCheckedAt: null,
    updatesCount: 0,
    lastHealth: null,
    lastCheckedAt: null,
    wpVersion: null,
    phpVersion: null,
    needsAttention: null,
    lockedByRunId: null,
    lockedAt: null,
    createdAt: "2026-11-30T00:00:00.000Z",
    updatedAt: "2026-11-30T00:00:00.000Z",
    ...overrides,
  };
}

const sites = [
  site({ id: "1", name: "Alpha Shop", url: "https://alpha.example", connectionMode: "ssh", tags: ["client", "shop"] }),
  site({ id: "2", name: "Beta Blog", url: "https://beta.example", connectionMode: "connector", tags: ["client"] }),
  site({ id: "3", name: "Gamma", url: "https://shop.gamma.example", connectionMode: "connector", tags: [] }),
];
const ids = (found: Site[]) => found.map((s) => s.id);

describe("filterSites", () => {
  it("returns everything with no filter", () => {
    expect(ids(filterSites(sites, NO_FILTER))).toEqual(["1", "2", "3"]);
  });

  it("searches name, address and tags, ignoring case", () => {
    expect(ids(filterSites(sites, { ...NO_FILTER, query: "BETA" }))).toEqual(["2"]);
    expect(ids(filterSites(sites, { ...NO_FILTER, query: "shop" }))).toEqual(["1", "3"]);
    expect(ids(filterSites(sites, { ...NO_FILTER, query: "gamma.example" }))).toEqual(["3"]);
  });

  it("needs every word to match", () => {
    expect(ids(filterSites(sites, { ...NO_FILTER, query: "client blog" }))).toEqual(["2"]);
    expect(ids(filterSites(sites, { ...NO_FILTER, query: "client missing" }))).toEqual([]);
  });

  it("filters by connection mode and by tag, and combines them", () => {
    expect(ids(filterSites(sites, { ...NO_FILTER, mode: "connector" }))).toEqual(["2", "3"]);
    expect(ids(filterSites(sites, { ...NO_FILTER, tag: "client" }))).toEqual(["1", "2"]);
    expect(ids(filterSites(sites, { query: "a", mode: "connector", tag: "client" }))).toEqual(["2"]);
  });
});

describe("allTags", () => {
  it("lists each tag once, sorted", () => {
    expect(allTags(sites)).toEqual(["client", "shop"]);
    expect(allTags([])).toEqual([]);
  });
});

describe("healthLevel", () => {
  it("reads the level and treats anything else as unknown", () => {
    expect(healthLevel({ lastHealth: { level: "ok" } })).toBe("ok");
    expect(healthLevel({ lastHealth: { level: "fail" } })).toBe("fail");
    expect(healthLevel({ lastHealth: null })).toBe("unknown");
    expect(healthLevel({ lastHealth: { level: "purple" } })).toBe("unknown");
    expect(healthLevel({ lastHealth: "ok" })).toBe("unknown");
  });
});

describe("parseTags", () => {
  it("splits on commas and drops blanks", () => {
    expect(parseTags(" client, shop ,, vip ")).toEqual(["client", "shop", "vip"]);
    expect(parseTags("   ")).toEqual([]);
  });
});

describe("siteState", () => {
  const health = (level: string) => ({ level, reasons: [], pages: [], checkedAt: "" });

  it("gives one state per site, the most urgent one", () => {
    const cases: [Partial<Site>, string][] = [
      [{ needsAttention: "broken", lastHealth: health("ok"), connectionStatus: "connected" }, "broken"],
      [{ needsAttention: "interrupted", lastHealth: health("fail") }, "interrupted"],
      [{ lastHealth: health("fail"), connectionStatus: "error" }, "notLoading"],
      [{ lastHealth: health("ok"), connectionStatus: "error" }, "connection"],
      [{ lastHealth: health("warn"), connectionStatus: "connected" }, "warn"],
      [{ lastHealth: null, connectionStatus: "pending" }, "notConnected"],
      [{ lastHealth: null, connectionStatus: "connected" }, "unknown"],
      [{ lastHealth: health("ok"), connectionStatus: "connected" }, "healthy"],
    ];
    for (const [overrides, expected] of cases) {
      expect(siteState(site(overrides)), JSON.stringify(overrides)).toBe(expected);
    }
  });

  it("puts sites that want a look first, most urgent first, then sorts by name", () => {
    const sites = [
      site({ name: "Alpha", lastHealth: health("ok"), connectionStatus: "connected" }),
      site({ name: "Bravo", lastHealth: health("warn"), connectionStatus: "connected" }),
      site({ name: "Charlie", connectionStatus: "pending" }),
      site({ name: "Delta", needsAttention: "broken", connectionStatus: "connected" }),
      site({ name: "Echo", connectionStatus: "error" }),
    ];
    expect(sortSites(sites).map((entry) => entry.name)).toEqual(["Delta", "Echo", "Bravo", "Alpha", "Charlie"]);
    expect(sites.filter(needsAttention).map((entry) => entry.name)).toEqual(["Bravo", "Delta", "Echo"]);
  });
});
