import { Download, Puzzle } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { Mono } from "@/components/Mono";
import { PageHeader } from "@/components/PageHeader";
import { LoadingBlocks } from "@/components/Skeleton";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { filterFleet, fleetIndex, type FleetFilter } from "@/features/plugins/fleet";
import type { InstallPreset } from "@/features/runs/RunSetup";
import { useSites } from "@/features/sites/queries";

/** Every plugin and theme across all sites: who runs what, and which versions are behind. */
export function PluginsPage() {
  const { t } = useTranslation();
  const sites = useSites();
  const [filter, setFilter] = useState<FleetFilter>({ query: "", olderThan: "", updatesOnly: false });
  const items = filterFleet(fleetIndex(sites.data ?? []), filter);

  return (
    <>
      <PageHeader title={t("plugins.title")} description={t("plugins.description")} />
      {sites.error ? <ErrorNote error={sites.error} /> : null}
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <Input
          aria-label={t("plugins.search")}
          placeholder={t("plugins.search")}
          className="w-64"
          value={filter.query}
          onChange={(event) => setFilter({ ...filter, query: event.target.value })}
        />
        <Input
          aria-label={t("plugins.olderThan")}
          placeholder={t("plugins.olderThan")}
          className="w-44 font-mono"
          value={filter.olderThan}
          onChange={(event) => setFilter({ ...filter, olderThan: event.target.value })}
        />
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            className="size-4 accent-primary"
            checked={filter.updatesOnly}
            onChange={(event) => setFilter({ ...filter, updatesOnly: event.target.checked })}
          />
          {t("plugins.updatesOnly")}
        </label>
      </div>
      {sites.isPending ? <LoadingBlocks /> : null}
      {sites.data && items.length === 0 ? <EmptyState icon={Puzzle} message={t("plugins.none")} /> : null}
      <ul className="flex flex-col gap-3">
        {items.map((item) => {
          const siteIds = [...new Set(item.installs.map((install) => install.siteId))];
          return (
            <li key={`${item.kind}:${item.slug}`} className="rounded-xl border p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="flex items-center gap-2">
                  <span className="font-medium">{item.name}</span>
                  <Mono className="text-xs text-muted-foreground">{item.slug}</Mono>
                  <Badge variant="outline">{t(`plugins.kind.${item.kind}`)}</Badge>
                </span>
                <Button size="sm" variant="outline" asChild>
                  <Link to="/runs" state={{ install: true, siteIds } satisfies InstallPreset}>
                    <Download aria-hidden="true" />
                    {t("plugins.updateSites", { count: siteIds.length })}
                  </Link>
                </Button>
              </div>
              <ul className="mt-2 grid gap-1 text-sm md:grid-cols-2">
                {item.installs.map((install) => (
                  <li key={install.siteId} className="flex items-center justify-between gap-2">
                    <Link to={`/sites/${install.siteId}`} className="truncate hover:underline">
                      {install.siteName}
                    </Link>
                    <span className="flex items-center gap-2">
                      <Mono className="text-xs">{install.version}</Mono>
                      {install.updateVersion ? (
                        <Badge variant="secondary" className="font-mono">
                          {t("plugins.toVersion", { version: install.updateVersion })}
                        </Badge>
                      ) : null}
                      {install.active ? null : (
                        <span className="text-xs text-muted-foreground">{t("plugins.inactive")}</span>
                      )}
                    </span>
                  </li>
                ))}
              </ul>
            </li>
          );
        })}
      </ul>
    </>
  );
}
