import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, type ConnectionMode, type CreateSite, type Site, type UpdateSite } from "@/lib/api";

const SITES_KEY = ["sites"] as const;
const siteKey = (id: string) => ["sites", id] as const;

export function useSites() {
  return useQuery({ queryKey: SITES_KEY, queryFn: api.listSites });
}

export function useSite(id: string) {
  return useQuery({ queryKey: siteKey(id), queryFn: () => api.getSite(id) });
}

export function useSiteHistory(id: string) {
  return useQuery({ queryKey: [...siteKey(id), "history"], queryFn: () => api.siteHistory(id) });
}

/** After a change to one site: remember the new version and refresh the list. */
function useSiteSaved() {
  const queryClient = useQueryClient();
  return (site: Site) => {
    queryClient.setQueryData(siteKey(site.id), site);
    void queryClient.invalidateQueries({ queryKey: SITES_KEY, exact: true });
  };
}

export function useCreateSite() {
  const onSuccess = useSiteSaved();
  return useMutation({ mutationFn: (input: CreateSite) => api.createSite(input), onSuccess });
}

export function useUpdateSite(id: string) {
  const onSuccess = useSiteSaved();
  return useMutation({ mutationFn: (input: UpdateSite) => api.updateSite(id, input), onSuccess });
}

export function useSwitchConnection(id: string) {
  const onSuccess = useSiteSaved();
  return useMutation({ mutationFn: (mode: ConnectionMode) => api.switchSiteConnection(id, mode), onSuccess });
}

/** Deletes a site. With `alsoRemoveFromServer`, FleetPress first removes itself from the server. */
export function useDeleteSite(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (alsoRemoveFromServer: boolean) => {
      if (alsoRemoveFromServer) {
        await api.sshRemoveFromServer(id);
      }
      await api.deleteSite(id);
    },
    onSuccess: () => {
      queryClient.removeQueries({ queryKey: siteKey(id) });
      void queryClient.invalidateQueries({ queryKey: SITES_KEY, exact: true });
    },
  });
}

export function useImportSites() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (csv: string) => api.importSites(csv),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: SITES_KEY, exact: true }),
  });
}

/** The fields of a site that the edit form and the Notes tab send back. */
export function toUpdate(site: Site): UpdateSite {
  return {
    name: site.name,
    url: site.url,
    tags: site.tags,
    notes: site.notes,
    extraCheckUrls: site.extraCheckUrls,
    excludedSlugs: site.excludedSlugs,
  };
}
