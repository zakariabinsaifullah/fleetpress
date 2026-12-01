import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, type RunFilter, type RunOptions } from "@/lib/api";

export const RUNS_KEY = ["runs"] as const;
export const runKey = (id: string) => ["runs", id] as const;
export const runLogsKey = (id: string) => ["runs", id, "logs"] as const;
export const ACTIVE_RUN_KEY = ["active-run"] as const;

/** Earlier runs, newest first, optionally only some of them. */
export function useRuns(filter: RunFilter = {}) {
  return useQuery({ queryKey: [...RUNS_KEY, "list", filter], queryFn: () => api.listRuns(filter) });
}

/** The id of the run in progress, or `null`. Kept current by `RunEventsSync`. */
export function useActiveRun() {
  return useQuery({ queryKey: ACTIVE_RUN_KEY, queryFn: api.activeRun });
}

export function useRun(id: string) {
  return useQuery({ queryKey: runKey(id), queryFn: () => api.getRun(id) });
}

export function useRunLogs(id: string) {
  return useQuery({ queryKey: runLogsKey(id), queryFn: () => api.getRunLogs(id) });
}

export function useStartRun() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ siteIds, options }: { siteIds: string[]; options: RunOptions }) => api.startRun(siteIds, options),
    onSuccess: (run) => {
      queryClient.setQueryData(ACTIVE_RUN_KEY, run.id);
      void queryClient.invalidateQueries({ queryKey: [...RUNS_KEY, "list"] });
    },
    // Another run may have started meanwhile: look again.
    onError: () => void queryClient.invalidateQueries({ queryKey: ACTIVE_RUN_KEY }),
  });
}

export function useStopRun(id: string) {
  return useMutation({ mutationFn: () => api.stopRun(id) });
}

/** The backups a run recorded for one site, for the recovery card. */
export function useRunBackups(runId: string, siteId: string) {
  return useQuery({
    queryKey: [...runKey(runId), "backups", siteId],
    queryFn: () => api.listRunBackups(runId, siteId),
  });
}

/** Recovery actions for a site a run left broken. Both check the site afterwards. */
export function useRecovery(siteId: string) {
  const queryClient = useQueryClient();
  const onSettled = () => void queryClient.invalidateQueries({ queryKey: ["sites"] });
  return {
    restore: useMutation({ mutationFn: (backupId: string) => api.restoreSiteBackup(siteId, backupId), onSettled }),
    disable: useMutation({ mutationFn: (slug: string) => api.disableSitePlugin(siteId, slug), onSettled }),
  };
}
