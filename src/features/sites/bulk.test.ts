import { describe, expect, it } from "vitest";

import type { Site } from "@/lib/api";

import { splitBusy, stillThere, withTag } from "./bulk";

const site = (id: string, extra: Partial<Site> = {}): Site =>
  ({
    id,
    name: id,
    url: `https://${id}.example`,
    tags: [],
    notes: "",
    extraCheckUrls: [],
    excludedSlugs: [],
    lockedByRunId: null,
    ...extra,
  }) as Site;

describe("bulk actions", () => {
  it("adds a tag once, ignoring letter case", () => {
    expect(withTag(site("a", { tags: ["Client"] }), "vip")?.tags).toEqual(["Client", "vip"]);
    expect(withTag(site("a", { tags: ["Client"] }), "client")).toBeNull();
    expect(withTag(site("a"), "  ")).toBeNull();
  });

  it("keeps busy sites out of a bulk delete", () => {
    const { free, busy } = splitBusy([site("a"), site("b", { lockedByRunId: "run-1" })]);
    expect(free.map((s) => s.id)).toEqual(["a"]);
    expect(busy.map((s) => s.id)).toEqual(["b"]);
  });

  it("acts only on chosen sites that still exist", () => {
    expect(stillThere(new Set(["a", "gone"]), [site("a"), site("b")]).map((s) => s.id)).toEqual(["a"]);
  });
});
