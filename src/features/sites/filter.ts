import type { ConnectionMode, Site } from "@/lib/api";

export interface SiteFilter {
  /** Free text matched against name, address and tags. */
  query: string;
  mode: ConnectionMode | "all";
  /** A tag the site must have, or `null` for any. */
  tag: string | null;
}

export const NO_FILTER: SiteFilter = { query: "", mode: "all", tag: null };

export function filterSites(sites: readonly Site[], filter: SiteFilter): Site[] {
  const words = filter.query.toLowerCase().split(/\s+/).filter(Boolean);
  return sites.filter((site) => {
    if (filter.mode !== "all" && site.connectionMode !== filter.mode) {
      return false;
    }
    if (filter.tag !== null && !site.tags.includes(filter.tag)) {
      return false;
    }
    const haystack = [site.name, site.url, ...site.tags].join(" ").toLowerCase();
    return words.every((word) => haystack.includes(word));
  });
}

/** Every tag in use, each once, sorted for display. */
export function allTags(sites: readonly Site[]): string[] {
  return [...new Set(sites.flatMap((site) => site.tags))].sort((a, b) => a.localeCompare(b));
}

export type HealthLevel = "ok" | "warn" | "fail" | "unknown";

/** The site's last health result. `unknown` until a check has run (checks arrive in Phase 5). */
export function healthLevel(site: Pick<Site, "lastHealth">): HealthLevel {
  const health = site.lastHealth;
  if (typeof health === "object" && health !== null && "level" in health) {
    const { level } = health;
    if (level === "ok" || level === "warn" || level === "fail") {
      return level;
    }
  }
  return "unknown";
}

/** Splits what a user typed in a tags box: "client, shop" → ["client", "shop"]. */
export function parseTags(text: string): string[] {
  return text
    .split(",")
    .map((tag) => tag.trim())
    .filter(Boolean);
}
