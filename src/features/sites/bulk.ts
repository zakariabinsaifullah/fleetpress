import type { Site, UpdateSite } from "@/lib/api";

import { toUpdate } from "./queries";

/** The site's edit with one more tag, unless it already has it (any letter case). */
export function withTag(site: Site, tag: string): UpdateSite | null {
  const clean = tag.trim();
  if (clean === "" || site.tags.some((existing) => existing.toLowerCase() === clean.toLowerCase())) {
    return null;
  }
  return { ...toUpdate(site), tags: [...site.tags, clean] };
}

/** Splits the chosen sites into those that can be deleted now and those a run is working on. */
export function splitBusy(sites: Site[]): { free: Site[]; busy: Site[] } {
  return {
    free: sites.filter((site) => site.lockedByRunId === null),
    busy: sites.filter((site) => site.lockedByRunId !== null),
  };
}

/** The chosen ids that still belong to a site (sites can disappear between clicks). */
export function stillThere(selected: ReadonlySet<string>, sites: Site[]): Site[] {
  return sites.filter((site) => selected.has(site.id));
}
