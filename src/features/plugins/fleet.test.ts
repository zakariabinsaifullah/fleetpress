import { describe, expect, it } from "vitest";

import type { ExtensionInfo, Site } from "@/lib/api";

import { filterFleet, fleetIndex } from "./fleet";

const ext = (slug: string, version: string, update: string | null = null): ExtensionInfo => ({
  slug,
  name: slug.toUpperCase(),
  version,
  updateVersion: update,
  active: true,
  autoUpdate: false,
  updateBlockedReason: null,
});

const site = (id: string, plugins: ExtensionInfo[]): Site =>
  ({
    id,
    name: `Site ${id}`,
    inventory: {
      core: { version: "6.8", updateVersion: null, updateKind: null, minorUpdateVersion: null },
      plugins,
      themes: [],
      translationUpdates: 0,
      partial: false,
    },
  }) as unknown as Site;

const sites = [
  site("a", [ext("woocommerce", "9.1.0", "9.4.0"), ext("akismet", "5.5")]),
  site("b", [ext("woocommerce", "9.4.0")]),
  { id: "c", name: "Never checked", inventory: null } as unknown as Site,
];

describe("fleet-wide plugin search", () => {
  it("groups each plugin with the sites that run it, most used first", () => {
    const index = fleetIndex(sites);
    expect(index.map((item) => [item.slug, item.installs.length])).toEqual([
      ["woocommerce", 2],
      ["akismet", 1],
    ]);
  });

  it("finds sites with a plugin older than a version, or with an update waiting", () => {
    const index = fleetIndex(sites);
    const older = filterFleet(index, { query: "WOO", olderThan: "9.4", updatesOnly: false });
    expect(older.map((item) => item.installs.map((install) => install.siteId))).toEqual([["a"]]);
    const waiting = filterFleet(index, { query: "", olderThan: "", updatesOnly: true });
    expect(waiting.map((item) => item.slug)).toEqual(["woocommerce"]);
    expect(filterFleet(index, { query: "nothing", olderThan: "", updatesOnly: false })).toEqual([]);
  });
});
