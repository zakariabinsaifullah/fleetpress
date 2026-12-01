import { describe, expect, it } from "vitest";

import type { ExtensionInfo, Site } from "@/lib/api";

import { digestOf, previewRun } from "./preview";

const ext = (slug: string, update: string | null, blocked = false): ExtensionInfo => ({
  slug,
  name: slug,
  version: "1.0",
  updateVersion: update,
  active: true,
  autoUpdate: false,
  updateBlockedReason: blocked ? "licence" : null,
});

const site = (plugins: ExtensionInfo[], extra: Partial<Site> = {}): Site =>
  ({
    excludedSlugs: [],
    inventory: {
      core: { version: "6.8.1", updateVersion: "6.9", updateKind: "major", minorUpdateVersion: "6.8.3" },
      plugins,
      themes: [ext("twentyfive", "2.0")],
      translationUpdates: 2,
      partial: false,
    },
    ...extra,
  }) as Site;

const ALL = {
  checkOnly: false,
  includeCore: true,
  includeThemes: true,
  includeTranslations: true,
  updateAnyway: false,
  testSitesFirst: false,
};

describe("run preview", () => {
  it("counts what would be installed and what is left alone", () => {
    const sites = [
      site([ext("a", "2"), ext("b", null), ext("pro", "3", true)]),
      site([ext("a", "2"), ext("skip", "2")], { excludedSlugs: ["skip"] }),
      { excludedSlugs: [], inventory: null } as unknown as Site,
    ];
    expect(previewRun(sites, ALL, "minor")).toEqual({
      sites: 3,
      plugins: 2,
      themes: 2,
      core: 2,
      translations: 2,
      leftAlone: 2,
    });
  });

  it("follows the options and the WordPress policy", () => {
    const sites = [site([ext("a", "2")])];
    const none = previewRun(sites, { ...ALL, includeThemes: false, includeTranslations: false }, "none");
    expect([none.themes, none.translations, none.core]).toEqual([0, 0, 0]);
  });

  it("turns a run summary into a digest", () => {
    expect(digestOf({ updated: 8, rolledBack: 1, failedUpdates: 1, failed: 1, partial: 1 })).toEqual({
      updated: 8,
      rolledBack: 1,
      failed: 1,
      blocked: 0,
      needYou: 2,
    });
    expect(digestOf(null)).toBeNull();
  });
});
