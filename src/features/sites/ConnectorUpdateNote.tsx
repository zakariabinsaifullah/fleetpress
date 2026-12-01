import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowUpCircle, CircleCheck } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { api, type Site } from "@/lib/api";

import { versionAtLeast } from "./connectorVersion";

/**
 * On a Connector site whose plugin is older than the one this app brings: offers to update
 * it over the connection itself. The site stays connected; the old plugin is backed up first.
 */
export function ConnectorUpdateNote({ site }: { site: Site }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const bundled = useQuery({
    queryKey: ["bundled-connector-version"],
    queryFn: api.bundledConnectorVersion,
    staleTime: Infinity,
  });
  const update = useMutation({
    mutationFn: () => api.updateSiteConnector(site.id),
    onSettled: () => void queryClient.invalidateQueries({ queryKey: ["sites"] }),
  });

  if (update.isSuccess) {
    return (
      <p role="status" className="flex items-start gap-2 text-sm text-success-text">
        <CircleCheck className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
        {t("siteDetail.connector.updated", { version: update.data.connectorVersion ?? "" })}
      </p>
    );
  }
  const current = site.connectorVersion;
  if (
    site.connectionMode !== "connector" ||
    site.connectionStatus === "pending" ||
    !current ||
    !bundled.data ||
    versionAtLeast(current, bundled.data)
  ) {
    return null;
  }
  const busy = site.lockedByRunId !== null;

  return (
    <div className="flex flex-col gap-3 rounded-xl border bg-muted/40 p-4 text-sm sm:flex-row sm:items-center sm:justify-between">
      <p className="flex items-start gap-2">
        <ArrowUpCircle className="mt-0.5 size-4 shrink-0 text-primary" aria-hidden="true" />
        <span>
          <span className="font-medium">{t("siteDetail.connector.available", { version: bundled.data })}</span>{" "}
          <span className="text-muted-foreground">{t("siteDetail.connector.explain", { current })}</span>
        </span>
      </p>
      <Button
        size="sm"
        className="shrink-0"
        disabled={update.isPending || busy}
        title={busy ? t("errors.site_busy.message") : undefined}
        onClick={() => update.mutate()}
      >
        {update.isPending ? t("siteDetail.connector.updating") : t("siteDetail.connector.update")}
      </Button>
      {update.error ? <ErrorNote error={update.error} /> : null}
    </div>
  );
}
