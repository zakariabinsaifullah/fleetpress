import { ArrowRight, Globe, Search } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link, Navigate, useNavigate } from "react-router";

import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/ui/button";
import { attentionReason, summarize } from "@/features/dashboard/summary";
import { offerSetup } from "@/features/onboarding/setup";
import { useActiveRun, useRuns, useStartRun } from "@/features/runs/queries";
import { FIRST_OPTIONS, pick } from "@/features/runs/selection";
import { StatusBadge } from "@/features/runs/StatusBadge";
import type { HealthLevel } from "@/features/sites/filter";
import { useSettings } from "@/features/settings/useSettings";
import { useSites } from "@/features/sites/queries";
import { HealthLabel } from "@/features/sites/SiteBadges";
import { formatDateTime } from "@/lib/format";
import { cn } from "@/lib/utils";

function Card({ title, children, className }: { title: string; children: ReactNode; className?: string }) {
  return (
    <section className={cn("rounded-xl border p-5", className)}>
      <h2 className="mb-3 text-sm font-medium">{title}</h2>
      {children}
    </section>
  );
}

const HEALTH_ORDER: HealthLevel[] = ["ok", "warn", "fail", "unknown"];
/** Tiles with sites in them take their state's colour; empty ones stay grey. */
const TILE_TINT: Record<HealthLevel, string> = {
  ok: "bg-success-muted",
  warn: "bg-warning-muted",
  fail: "bg-danger-muted",
  unknown: "bg-muted/60",
};
const HEALTH_TONE: Record<HealthLevel, string> = {
  ok: "bg-success",
  warn: "bg-warning",
  fail: "bg-danger",
  unknown: "bg-muted-foreground/40",
};

export function DashboardPage() {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const sites = useSites();
  const runs = useRuns();
  const active = useActiveRun();
  const start = useStartRun();
  const error = sites.error ?? runs.error;
  const settings = useSettings();

  // A fresh install starts with the welcome screen instead.
  if (settings.data && sites.data && offerSetup(settings.data, sites.data)) {
    return <Navigate to="/welcome" replace />;
  }

  if (sites.data?.length === 0) {
    return (
      <>
        <PageHeader title={t("pages.dashboard.title")} />
        <EmptyState icon={Globe} message={t("dashboard.empty")} />
        <div className="mt-4 flex justify-center">
          <Button asChild>
            <Link to="/sites/new">{t("dashboard.addSite")}</Link>
          </Button>
        </div>
      </>
    );
  }

  const all = sites.data ?? [];
  const summary = summarize(all);
  const runnable = pick(all);
  const lastRun = runs.data?.[0];
  const checkAll = () =>
    start.mutate(
      { siteIds: runnable, options: FIRST_OPTIONS },
      { onSuccess: (run) => void navigate(`/runs/${run.id}`) },
    );

  return (
    <>
      <PageHeader title={t("pages.dashboard.title")} description={t("pages.dashboard.description")} />
      {error ? <ErrorNote error={error} /> : null}

      <div className="mb-6 flex flex-wrap items-center gap-4 rounded-xl border bg-muted/30 p-5">
        <div className="min-w-0 flex-1">
          <p className="font-medium">{t("dashboard.checkAll")}</p>
          <p className="mt-1 text-sm text-muted-foreground">
            {active.data
              ? t("runs.new.active")
              : runnable.length > 0
                ? t("dashboard.checkAllHint")
                : t("dashboard.noRunnable")}
          </p>
        </div>
        {active.data ? (
          <Button size="lg" variant="outline" asChild>
            <Link to={`/runs/${active.data}`}>{t("runs.new.viewActive")}</Link>
          </Button>
        ) : (
          <Button size="lg" disabled={runnable.length === 0 || start.isPending || sites.isPending} onClick={checkAll}>
            <Search aria-hidden="true" />
            {start.isPending ? t("runs.new.starting") : t("dashboard.checkAll")}
          </Button>
        )}
      </div>
      {start.error ? <ErrorNote error={start.error} /> : null}

      <div className="grid gap-4 md:grid-cols-2">
        <Card title={t("dashboard.health")}>
          <ul className="grid grid-cols-2 gap-3">
            {HEALTH_ORDER.map((level) => (
              <li
                key={level}
                className={cn("rounded-lg px-3 py-2.5", summary.health[level] > 0 ? TILE_TINT[level] : "bg-muted/40")}
              >
                <p className="text-2xl font-semibold tabular-nums">{summary.health[level]}</p>
                <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
                  <span className={cn("size-2 shrink-0 rounded-full", HEALTH_TONE[level])} aria-hidden="true" />
                  {t(`sites.health.${level}`)}
                </p>
              </li>
            ))}
          </ul>
        </Card>

        <Card title={t("dashboard.updates")}>
          {summary.updates === 0 ? (
            <p className="text-sm text-muted-foreground">{t("dashboard.upToDate")}</p>
          ) : (
            <>
              <p className="text-2xl font-semibold tabular-nums">{summary.updates}</p>
              <p className="text-sm text-muted-foreground">
                {t("dashboard.updatesAcross", { count: summary.sitesWithUpdates, updates: summary.updates })}
              </p>
              <Button className="mt-4" variant="outline" asChild>
                <Link to="/runs">
                  {t("dashboard.installUpdates")}
                  <ArrowRight aria-hidden="true" />
                </Link>
              </Button>
            </>
          )}
        </Card>

        <Card title={t("dashboard.attention")}>
          {summary.attention.length === 0 ? (
            <p className="text-sm text-muted-foreground">{t("dashboard.noAttention")}</p>
          ) : (
            <ul className="divide-y">
              {summary.attention.map((site) => (
                <li key={site.id}>
                  <Link
                    to={`/sites/${site.id}`}
                    className="flex items-center justify-between gap-3 rounded-sm py-2 text-sm outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
                  >
                    <span className="min-w-0">
                      <span className="block truncate font-medium">{site.name}</span>
                      <span className="block text-xs text-muted-foreground">
                        {t(`dashboard.reason.${attentionReason(site) ?? "warn"}`)}
                      </span>
                    </span>
                    <HealthLabel site={site} />
                  </Link>
                </li>
              ))}
            </ul>
          )}
        </Card>

        <Card title={t("dashboard.lastRun")}>
          {lastRun ? (
            <Link
              to={`/runs/${lastRun.id}`}
              className="flex items-center justify-between gap-3 rounded-sm text-sm outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
            >
              <span className="min-w-0">
                <span className="block font-medium">{t(`runs.kind.${lastRun.kind}`)}</span>
                <span className="block text-xs text-muted-foreground">
                  {formatDateTime(lastRun.startedAt ?? lastRun.createdAt, i18n.language)}
                  {" · "}
                  {t("runs.history.sites", { count: lastRun.siteNames.length })}
                </span>
              </span>
              <StatusBadge status={lastRun.status} />
            </Link>
          ) : (
            <p className="text-sm text-muted-foreground">{t("dashboard.noRuns")}</p>
          )}
        </Card>
      </div>
    </>
  );
}
