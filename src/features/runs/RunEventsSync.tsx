import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";

import { events, type RunDetail, type RunLog } from "@/lib/api";

import { ACTIVE_RUN_KEY, runKey, runLogsKey, RUNS_KEY } from "./queries";

/** Applies live run progress to the cached data, so every screen shows it. Renders nothing. */
export function RunEventsSync() {
  const queryClient = useQueryClient();

  useEffect(() => {
    const subscriptions = [
      events.onRunLog((log) => {
        queryClient.setQueryData(runLogsKey(log.runId), (lines: RunLog[] | undefined) =>
          // Not loaded yet: the load will include this line. Loaded: add it once.
          lines === undefined || lines.some((line) => line.id === log.id) ? lines : [...lines, log],
        );
      }),
      events.onRunSiteStatus((site) => {
        // A site is locked while a run works on it and unlocked after: buttons that would
        // change it follow that, so the site list is read again at those moments.
        if (site.status !== "queued" && (site.status === "running" ? site.currentStep === "connect" : true)) {
          void queryClient.invalidateQueries({ queryKey: ["sites"] });
        }
        queryClient.setQueryData(runKey(site.runId), (detail: RunDetail | undefined) =>
          detail === undefined
            ? detail
            : {
                run: detail.run.status === "queued" ? { ...detail.run, status: "running" as const } : detail.run,
                sites: detail.sites.map((existing) => (existing.siteId === site.siteId ? site : existing)),
              },
        );
      }),
      events.onRunFinished(() => {
        queryClient.setQueryData(ACTIVE_RUN_KEY, null);
        // Reload the run from the database, which is the source of truth, and the sites it changed.
        void queryClient.invalidateQueries({ queryKey: RUNS_KEY });
        void queryClient.invalidateQueries({ queryKey: ["sites"] });
      }),
    ];
    return () => {
      for (const subscription of subscriptions) {
        void subscription.then((stop) => stop());
      }
    };
  }, [queryClient]);

  return null;
}
