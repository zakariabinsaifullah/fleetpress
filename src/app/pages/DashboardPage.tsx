import { ArrowRight, Globe, Search } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link, Navigate, useNavigate } from "react-router";

import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { PageHeader } from "@/components/PageHeader";
import { Panel } from "@/components/Panel";
import { LoadingBlocks } from "@/components/Skeleton";
import { Stat, StatStrip } from "@/components/StatStrip";
import { Button } from "@/components/ui/button";
import { attentionReason, summarize } from "@/features/dashboard/summary";
import { SecurityPanel } from "@/features/dashboard/SecurityPanel";
import { WatchPanel } from "@/features/dashboard/WatchPanel";
import { offerSetup } from "@/features/onboarding/setup";
import { useActiveRun, useRuns, useStartRun } from "@/features/runs/queries";
import type { InstallPreset } from "@/features/runs/RunSetup";
import { FIRST_OPTIONS, pick } from "@/features/runs/selection";
import { StatusBadge } from "@/features/runs/StatusBadge";
import type { HealthLevel } from "@/features/sites/filter";
import { useSettings } from "@/features/settings/useSettings";
import { useSites } from "@/features/sites/queries";
import { HealthLabel } from "@/features/sites/SiteBadges";
import { formatDateTime } from "@/lib/format";

function Card({ title, children, className }: { title: string; children: ReactNode; className?: string }) {
  return (
    <Panel title={title} className={className}>
      {children}
    </Panel>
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
      <PageHeader
        title={t("pages.dashboard.title")}
        context={
          active.data
            ? t("runs.new.active")
            : runnable.length > 0
              ? t("dashboard.checkAllHint")
              : t("dashboard.noRunnable")
        }
        actions={
          <>
            {summary.updates > 0 ? (
              <Button variant="outline" asChild>
                <Link to="/runs" state={{ install: true } satisfies InstallPreset}>
                  {t("dashboard.installUpdates")}
                  <ArrowRight aria-hidden="true" />
                </Link>
              </Button>
            ) : null}
            {active.data ? (
              <Button variant="outline" asChild>
                <Link to={`/runs/${active.data}`}>{t("runs.new.viewActive")}</Link>
              </Button>
            ) : (
              <Button disabled={runnable.length === 0 || start.isPending || sites.isPending} onClick={checkAll}>
                <Search aria-hidden="true" />
                {start.isPending ? t("runs.new.starting") : t("dashboard.checkAll")}
              </Button>
            )}
          </>
        }
      />
      {error ? <ErrorNote error={error} /> : null}
      {start.error ? <ErrorNote error={start.error} /> : null}

      {sites.isPending ? (
        <LoadingBlocks />
      ) : (
        <>
          <StatStrip className="mb-4">
            {HEALTH_ORDER.map((level) => (
              <Stat
                key={level}
                label={t(`sites.health.${level}`)}
                dot={HEALTH_TONE[level]}
                value={summary.health[level]}
                className={
                  summary.health[level] > 0 && level !== "ok" && level !== "unknown" ? TILE_TINT[level] : undefined
                }
              />
            ))}
            <Stat
              label={t("dashboard.updates")}
              value={summary.updates}
              caption={
                summary.updates > 0
                  ? t("dashboard.updatesAcross", { count: summary.sitesWithUpdates, updates: summary.updates })
                  : t("dashboard.upToDate")
              }
            />
          </StatStrip>

          <div className="grid gap-4 md:grid-cols-2">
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
          <SecurityPanel enabled={settings.data?.securityAlerts ?? false} />
          <WatchPanel sites={all} busy={Boolean(active.data)} />
        </>
      )}
    </>
  );
}
