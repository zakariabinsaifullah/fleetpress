import { describe, expect, it } from "vitest";

import type { Site } from "@/lib/api";

import { canRun, effective, FIRST_OPTIONS, loadOptions, pick, saveOptions, tagsOf } from "./selection";

function site(id: string, overrides: Partial<Site> = {}): Site {
  return { id, tags: [], updatesCount: 0, connectionStatus: "connected", ...overrides } as Site;
}

const SITES = [
  site("a", { tags: ["client", "shop"], updatesCount: 3 }),
  site("b", { tags: ["client"], connectionStatus: "error" }),
  site("c", { tags: ["hidden"], connectionStatus: "pending", updatesCount: 5 }),
  site("d", { updatesCount: 1 }),
];

function memory(initial?: string) {
  let value = initial ?? null;
  return { getItem: () => value, setItem: (_: string, next: string) => void (value = next) };
}

describe("choosing sites for a run", () => {
  it("offers every site whose connection was set up, even one with a connection problem", () => {
    expect(SITES.map(canRun)).toEqual([true, true, false, true]);
    expect(pick(SITES)).toEqual(["a", "b", "d"]);
  });

  it("selects only sites with updates, or by tag, never a site that is not connected", () => {
    expect(pick(SITES, (candidate) => candidate.updatesCount > 0)).toEqual(["a", "d"]);
    expect(pick(SITES, (candidate) => candidate.tags.includes("client"))).toEqual(["a", "b"]);
    expect(pick(SITES, (candidate) => candidate.tags.includes("hidden"))).toEqual([]);
    expect(tagsOf(SITES)).toEqual(["client", "shop"]);
  });
});

describe("run options", () => {
  it("is check only the first time", () => {
    expect(loadOptions(memory())).toEqual(FIRST_OPTIONS);
    expect(FIRST_OPTIONS.checkOnly).toBe(true);
    expect(loadOptions(memory("not json"))).toEqual(FIRST_OPTIONS);
    expect(loadOptions(memory('"text"'))).toEqual(FIRST_OPTIONS);
  });

  it("always starts on check only, and remembers only the extra update options", () => {
    const storage = memory();
    const chosen = {
      checkOnly: false,
      includeCore: true,
      includeThemes: true,
      includeTranslations: false,
      updateAnyway: true,
      testSitesFirst: false,
    };
    saveOptions(chosen, storage);
    expect(loadOptions(storage)).toEqual({ ...chosen, checkOnly: true, updateAnyway: false, testSitesFirst: false });
    expect(loadOptions(memory('{"checkOnly":false,"includeCore":"yes"}'))).toEqual(FIRST_OPTIONS);
  });

  it("sends no update options with a check", () => {
    const options = {
      checkOnly: true,
      includeCore: true,
      includeThemes: true,
      includeTranslations: true,
      updateAnyway: true,
      testSitesFirst: false,
    };
    expect(effective(options)).toEqual(FIRST_OPTIONS);
    expect(effective({ ...options, checkOnly: false })).toEqual({ ...options, checkOnly: false });
  });
});
