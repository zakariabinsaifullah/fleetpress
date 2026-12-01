import type { RunOptions, Site } from "@/lib/api";

/** A site can be part of a run once its connection has been set up. */
export function canRun(site: Pick<Site, "connectionStatus">): boolean {
  return site.connectionStatus !== "pending";
}

/** Every tag used by the sites that can run, sorted. */
export function tagsOf(sites: Site[]): string[] {
  return [...new Set(sites.filter(canRun).flatMap((site) => site.tags))].sort((a, b) => a.localeCompare(b));
}

/** The ids of the runnable sites that match. */
export function pick(sites: Site[], matches: (site: Site) => boolean = () => true): string[] {
  return sites.filter((site) => canRun(site) && matches(site)).map((site) => site.id);
}

/** The first time, a run only looks. Nothing is installed until the user chooses it. */
export const FIRST_OPTIONS: RunOptions = {
  checkOnly: true,
  includeCore: false,
  includeThemes: false,
  includeTranslations: false,
  updateAnyway: false,
  testSitesFirst: false,
};

const STORAGE_KEY = "fleetpress.runOptions";

/**
 * The options used last time, or the first-time defaults. Every visit starts on "Check
 * only": installing updates is always chosen on purpose, never carried over.
 */
export function loadOptions(storage: Pick<Storage, "getItem"> = localStorage): RunOptions {
  try {
    const stored: unknown = JSON.parse(storage.getItem(STORAGE_KEY) ?? "null");
    if (typeof stored !== "object" || stored === null) {
      return FIRST_OPTIONS;
    }
    const saved = stored as Record<string, unknown>;
    const flag = (name: keyof RunOptions) => (typeof saved[name] === "boolean" ? saved[name] : FIRST_OPTIONS[name]);
    return {
      checkOnly: true,
      includeCore: flag("includeCore"),
      includeThemes: flag("includeThemes"),
      includeTranslations: flag("includeTranslations"),
      // Updating a site that is already broken is never remembered: it has to be chosen each time.
      updateAnyway: false,
      testSitesFirst: flag("testSitesFirst"),
    };
  } catch {
    return FIRST_OPTIONS;
  }
}

export function saveOptions(options: RunOptions, storage: Pick<Storage, "setItem"> = localStorage): void {
  storage.setItem(STORAGE_KEY, JSON.stringify({ ...options, checkOnly: true, updateAnyway: false }));
}

/** What is sent to the backend: a check ignores every update option. */
export function effective(options: RunOptions): RunOptions {
  return options.checkOnly ? { ...FIRST_OPTIONS } : options;
}
