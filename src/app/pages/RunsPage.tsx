import { ListChecks } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/ui/button";
import { useActiveRun, useRuns } from "@/features/runs/queries";
import { RunSetup } from "@/features/runs/RunSetup";
import { StatusBadge } from "@/features/runs/StatusBadge";
import { useSites } from "@/features/sites/queries";
import type { RunFilter, RunStatus } from "@/lib/api";
import { formatDateTime } from "@/lib/format";

const FILTER_STATUSES: RunStatus[] = ["succeeded", "partial", "failed", "skipped", "stopped", "interrupted"];
const SELECT =
  "h-8 rounded-lg border border-input bg-transparent px-2.5 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 dark:bg-input/30";

export function RunsPage() {
  const { t, i18n } = useTranslation();
  const sites = useSites();
  const [filter, setFilter] = useState<RunFilter>({});
  const runs = useRuns(filter);
  const filtered = filter.siteId !== undefined || filter.status !== undefined;
  const active = useActiveRun();
  const error = sites.error ?? runs.error ?? active.error;

  return (
    <>
      <PageHeader title={t("pages.runs.title")} description={t("runs.new.title")} />
      {error ? <ErrorNote error={error} /> : null}

      {/* A second run is not offered while one is in progress. */}
      {active.data ? (
        <div className="flex flex-wrap items-center gap-3 rounded-lg border bg-muted/40 px-4 py-3 text-sm">
          <p className="min-w-0 flex-1">{t("runs.new.active")}</p>
          <Button asChild>
            <Link to={`/runs/${active.data}`}>{t("runs.new.viewActive")}</Link>
          </Button>
        </div>
      ) : null}
      {active.data === null && sites.data ? (
        sites.data.length > 0 ? (
          <RunSetup sites={sites.data} />
        ) : (
          <EmptyState icon={ListChecks} message={t("runs.new.noSites")} />
        )
      ) : null}

      <section className="mt-8">
        <div className="mb-2 flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-sm font-medium">{t("runs.history.title")}</h2>
          <div className="flex flex-wrap gap-2">
            <select
              aria-label={t("runs.history.filterSite")}
              className={SELECT}
              value={filter.siteId ?? ""}
              onChange={(event) => setFilter({ ...filter, siteId: event.target.value || undefined })}
            >
              <option value="">{t("runs.history.allSites")}</option>
              {(sites.data ?? []).map((site) => (
                <option key={site.id} value={site.id}>
                  {site.name}
                </option>
              ))}
            </select>
            <select
              aria-label={t("runs.history.filterStatus")}
              className={SELECT}
              value={filter.status ?? ""}
              onChange={(event) =>
                setFilter({ ...filter, status: FILTER_STATUSES.find((status) => status === event.target.value) })
              }
            >
              <option value="">{t("runs.history.allStatuses")}</option>
              {FILTER_STATUSES.map((status) => (
                <option key={status} value={status}>
                  {t(`runs.status.${status}`)}
                </option>
              ))}
            </select>
          </div>
        </div>
        {runs.data?.length === 0 ? (
          <p className="text-sm text-muted-foreground">
            {filtered ? t("runs.history.noMatches") : t("runs.history.empty")}
          </p>
        ) : null}
        {runs.data && runs.data.length > 0 ? (
          <ul className="divide-y rounded-xl border">
            {runs.data.map((run) => (
              <li key={run.id}>
                <Link
                  to={`/runs/${run.id}`}
                  className="flex items-center justify-between gap-4 px-4 py-3 text-sm outline-none hover:bg-accent/50 focus-visible:ring-3 focus-visible:ring-ring/50"
                >
                  <span className="min-w-0">
                    <span className="font-medium">{t(`runs.kind.${run.kind}`)}</span>
                    <span className="text-muted-foreground">
                      {" · "}
                      {formatDateTime(run.startedAt ?? run.createdAt, i18n.language)}
                      {` · ${run.siteNames.length === 1 ? run.siteNames[0] : t("runs.history.sites", { count: run.siteNames.length })}`}
                    </span>
                  </span>
                  <StatusBadge status={run.status} />
                </Link>
              </li>
            ))}
          </ul>
        ) : null}
      </section>
    </>
  );
}
