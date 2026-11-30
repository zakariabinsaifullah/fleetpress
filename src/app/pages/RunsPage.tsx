import { ListChecks } from "lucide-react";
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
import { formatDateTime } from "@/lib/format";

export function RunsPage() {
  const { t, i18n } = useTranslation();
  const sites = useSites();
  const runs = useRuns();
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
        <h2 className="mb-2 text-sm font-medium">{t("runs.history.title")}</h2>
        {runs.data?.length === 0 ? <p className="text-sm text-muted-foreground">{t("runs.history.empty")}</p> : null}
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
                      {run.summary?.sites ? ` · ${t("runs.history.sites", { count: run.summary.sites })}` : null}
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
