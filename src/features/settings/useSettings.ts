import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, type Settings } from "@/lib/api";

const SETTINGS_KEY = ["settings"] as const;

/** The saved settings. The backend database is the source of truth. */
export function useSettings() {
  return useQuery({ queryKey: SETTINGS_KEY, queryFn: api.getSettings, staleTime: Infinity });
}

/** Saves a change and updates the cached settings with what the backend stored. */
export function useUpdateSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.updateSettings,
    onSuccess: (saved: Settings) => queryClient.setQueryData(SETTINGS_KEY, saved),
  });
}
