import { versionAtLeast } from "@/features/sites/connectorVersion";
import type { Site } from "@/lib/api";

export interface Install {
  siteId: string;
  siteName: string;
  version: string;
  updateVersion: string | null;
  active: boolean;
}

export interface FleetItem {
  slug: string;
  name: string;
  kind: "plugin" | "theme";
  installs: Install[];
}

/** Every plugin and theme across the sites, from what each site last reported. */
export function fleetIndex(sites: Site[]): FleetItem[] {
  const items = new Map<string, FleetItem>();
  for (const site of sites) {
    const inventory = site.inventory;
    if (!inventory) {
      continue;
    }
    for (const [kind, list] of [
      ["plugin", inventory.plugins],
      ["theme", inventory.themes],
    ] as const) {
      for (const item of list) {
        const key = `${kind}:${item.slug}`;
        const entry = items.get(key) ?? { slug: item.slug, name: item.name, kind, installs: [] };
        entry.installs.push({
          siteId: site.id,
          siteName: site.name,
          version: item.version,
          updateVersion: item.updateVersion,
          active: item.active,
        });
        items.set(key, entry);
      }
    }
  }
  return [...items.values()].sort((a, b) => b.installs.length - a.installs.length || a.name.localeCompare(b.name));
}

export interface FleetFilter {
  /** Part of the name or slug, any letter case. */
  query: string;
  /** Only installs older than this version ("" for any). */
  olderThan: string;
  /** Only installs with an update waiting. */
  updatesOnly: boolean;
}

/** The items (and, inside each, the installs) that match. Items with no install left are dropped. */
export function filterFleet(items: FleetItem[], filter: FleetFilter): FleetItem[] {
  const query = filter.query.trim().toLowerCase();
  const older = filter.olderThan.trim();
  return items
    .filter((item) => query === "" || item.name.toLowerCase().includes(query) || item.slug.includes(query))
    .map((item) => ({
      ...item,
      installs: item.installs.filter(
        (install) =>
          (older === "" || !versionAtLeast(install.version, older)) &&
          (!filter.updatesOnly || install.updateVersion !== null),
      ),
    }))
    .filter((item) => item.installs.length > 0);
}
