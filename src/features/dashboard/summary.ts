import { healthLevel, type HealthLevel } from "@/features/sites/filter";
import type { Site } from "@/lib/api";

export interface FleetSummary {
  /** How many sites are in each health state. `unknown` means never checked. */
  health: Record<HealthLevel, number>;
  /** Updates waiting, added up over every site. */
  updates: number;
  /** How many sites have at least one update waiting. */
  sitesWithUpdates: number;
  /** Sites that want a look, most urgent first. */
  attention: Site[];
}

/** Why a site wants a look, or `null` if it does not. Ordered by urgency. */
export type AttentionReason = "broken" | "interrupted" | "notLoading" | "connection" | "warn";

export function attentionReason(site: Site): AttentionReason | null {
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
  return health === "warn" ? "warn" : null;
}

const URGENCY: AttentionReason[] = ["broken", "interrupted", "notLoading", "connection", "warn"];

/** The numbers on the dashboard, from the sites as stored. */
export function summarize(sites: Site[]): FleetSummary {
  const health: Record<HealthLevel, number> = { ok: 0, warn: 0, fail: 0, unknown: 0 };
  for (const site of sites) {
    health[healthLevel(site)] += 1;
  }
  const flagged = sites
    .map((site) => ({ site, reason: attentionReason(site) }))
    .filter((entry): entry is { site: Site; reason: AttentionReason } => entry.reason !== null)
    .sort((a, b) => URGENCY.indexOf(a.reason) - URGENCY.indexOf(b.reason) || a.site.name.localeCompare(b.site.name));
  return {
    health,
    updates: sites.reduce((total, site) => total + site.updatesCount, 0),
    sitesWithUpdates: sites.filter((site) => site.updatesCount > 0).length,
    attention: flagged.map((entry) => entry.site),
  };
}
