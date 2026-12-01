import type { CorePolicy, RunOptions, Site } from "@/lib/api";

export interface RunPreview {
  sites: number;
  plugins: number;
  themes: number;
  /** Sites where WordPress itself would be updated. */
  core: number;
  /** Sites with translation updates. */
  translations: number;
  /** Updates that cannot be installed (licence, requirements) or are on a "never update" list. */
  leftAlone: number;
}

/** What an update run over these sites would do, from what each site last reported. */
export function previewRun(sites: Site[], options: RunOptions, corePolicy: CorePolicy): RunPreview {
  const preview: RunPreview = { sites: sites.length, plugins: 0, themes: 0, core: 0, translations: 0, leftAlone: 0 };
  for (const site of sites) {
    const inventory = site.inventory;
    if (!inventory) {
      continue;
    }
    for (const plugin of inventory.plugins) {
      if (plugin.updateVersion) {
        if (plugin.updateBlockedReason || site.excludedSlugs.includes(plugin.slug)) {
          preview.leftAlone += 1;
        } else {
          preview.plugins += 1;
        }
      }
    }
    if (options.includeThemes) {
      for (const theme of inventory.themes) {
        if (theme.updateVersion) {
          if (theme.updateBlockedReason || site.excludedSlugs.includes(theme.slug)) {
            preview.leftAlone += 1;
          } else {
            preview.themes += 1;
          }
        }
      }
    }
    const coreTarget = corePolicy === "major" ? inventory.core.updateVersion : inventory.core.minorUpdateVersion;
    if (options.includeCore && corePolicy !== "none" && coreTarget) {
      preview.core += 1;
    }
    if (options.includeTranslations && inventory.translationUpdates > 0) {
      preview.translations += 1;
    }
  }
  return preview;
}

export interface Digest {
  updated: number;
  rolledBack: number;
  failed: number;
  blocked: number;
  /** Sites that ended failed or partly done: worth a look. */
  needYou: number;
}

/** The headline of a finished update run, from its stored summary. */
export function digestOf(summary: Record<string, number> | null): Digest | null {
  if (!summary) {
    return null;
  }
  const n = (key: string) => summary[key] ?? 0;
  return {
    updated: n("updated"),
    rolledBack: n("rolledBack"),
    failed: n("failedUpdates"),
    blocked: n("blocked"),
    needYou: n("failed") + n("partial"),
  };
}
