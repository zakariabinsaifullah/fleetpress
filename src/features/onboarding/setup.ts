import type { RunListItem, Settings, Site } from "@/lib/api";

/**
 * First-run setup is offered only on a fresh install: setup was never finished or
 * skipped, and there are no sites yet. Someone who already added sites never sees it.
 */
export function offerSetup(settings: Pick<Settings, "onboardingDone">, sites: readonly Site[]): boolean {
  return !settings.onboardingDone && sites.length === 0;
}

/** Whether the "finish setting up" reminder should show: setup was started but not finished. */
export function setupUnfinished(settings: Pick<Settings, "onboardingDone">, sites: readonly Site[]): boolean {
  return !settings.onboardingDone && sites.length > 0;
}

/** Where the user is in setup, worked out from what exists, so it survives leaving the page. */
export type SetupStage =
  | { stage: "addSite" }
  | { stage: "connect"; site: Site }
  | { stage: "check" }
  | { stage: "checking"; runId: string }
  | { stage: "done"; runId: string };

export function setupStage(sites: readonly Site[], runs: readonly RunListItem[]): SetupStage {
  const first = sites[0];
  if (first === undefined) {
    return { stage: "addSite" };
  }
  if (sites.every((site) => site.connectionStatus === "pending")) {
    return { stage: "connect", site: first };
  }
  // Any finished run counts: the user has seen FleetPress do its job.
  const finished = runs.find((run) => run.status !== "queued" && run.status !== "running");
  if (finished) {
    return { stage: "done", runId: finished.id };
  }
  const running = runs[0];
  if (running) {
    return { stage: "checking", runId: running.id };
  }
  return { stage: "check" };
}
