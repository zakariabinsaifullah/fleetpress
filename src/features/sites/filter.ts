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

/**
 * A site's one state for display, most urgent first. Where the dashboard, the site list
 * and the sidebar each need "is something wrong here?", they all ask this.
 */
export const SITE_STATES = [
  "broken",
  "interrupted",
  "notLoading",
  "connection",
  "warn",
  "notConnected",
  "unknown",
  "healthy",
] as const;
export type SiteState = (typeof SITE_STATES)[number];

export function siteState(site: Pick<Site, "needsAttention" | "lastHealth" | "connectionStatus">): SiteState {
  if (site.needsAttention === "broken") {
    return "broken";
  }
  if (site.needsAttention === "interrupted") {
    return "interrupted";
  }
  const health = healthLevel(site);
  if (health === "fail") {
    return "notLoading";
  }
  if (site.connectionStatus === "error") {
    return "connection";
  }
  if (health === "warn") {
    return "warn";
  }
  if (site.connectionStatus === "pending") {
    return "notConnected";
  }
  return health === "ok" ? "healthy" : "unknown";
}

export type StateTone = "danger" | "warning" | "success" | "neutral";

export function stateTone(state: SiteState): StateTone {
  switch (state) {
    case "broken":
    case "notLoading":
    case "connection":
      return "danger";
    case "interrupted":
    case "warn":
      return "warning";
    case "healthy":
      return "success";
    case "notConnected":
    case "unknown":
      return "neutral";
  }
}

/** Whether a site wants the user to look at it. */
export function needsAttention(site: Pick<Site, "needsAttention" | "lastHealth" | "connectionStatus">): boolean {
  const tone = stateTone(siteState(site));
  return tone === "danger" || tone === "warning";
}

/** Sites that want a look first (most urgent first), then by name. */
export function sortSites<T extends Pick<Site, "name" | "needsAttention" | "lastHealth" | "connectionStatus">>(
  sites: readonly T[],
): T[] {
  const rank = (site: T) => SITE_STATES.indexOf(siteState(site));
  return [...sites].sort((a, b) => {
    const urgent = Number(needsAttention(b)) - Number(needsAttention(a));
    return urgent || (needsAttention(a) ? rank(a) - rank(b) : 0) || a.name.localeCompare(b.name);
  });
}

/** Splits what a user typed in a tags box: "client, shop" → ["client", "shop"]. */
export function parseTags(text: string): string[] {
  return text
    .split(",")
    .map((tag) => tag.trim())
    .filter(Boolean);
}
