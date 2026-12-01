import { ArrowLeft, Check, Copy, Square } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useParams } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { LoadingBlocks } from "@/components/Skeleton";
import { useRun, useRunLogs, useStopRun } from "@/features/runs/queries";
import { buildReport, isFinished, waitingUpdates } from "@/features/runs/results";
import { RunSiteCard } from "@/features/runs/RunSiteCard";
import { StatusBadge } from "@/features/runs/StatusBadge";
import { useSites } from "@/features/sites/queries";
import type { RunDetail, RunLog } from "@/lib/api";
import { copyText } from "@/lib/clipboard";
import { formatDateTime } from "@/lib/format";

/** A run: live while it is in progress, results once it has finished. */
export function RunDetailPage() {
  const { t } = useTranslation();
  const { id = "" } = useParams();
  const run = useRun(id);
  const logs = useRunLogs(id);

  return (
    <>
      <Link
        to="/runs"
        className="mb-4 inline-flex items-center gap-1.5 rounded-sm text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        <ArrowLeft className="size-4" aria-hidden="true" />
        {t("runs.detail.back")}
      </Link>
      {run.error ? <ErrorNote error={run.error} /> : null}
      {run.isPending ? <LoadingBlocks count={2} className="mt-4" /> : null}
      {run.data ? <RunView detail={run.data} logs={logs.data ?? []} /> : null}
    </>
  );
}

function RunView({ detail, logs }: { detail: RunDetail; logs: RunLog[] }) {
  const { t, i18n } = useTranslation();
  const { run } = detail;
  const sites = useSites();
  const stop = useStopRun(run.id);
  const [copied, setCopied] = useState(false);
  const finished = isFinished(run.status);
  const isCheck = run.kind === "check";
  const waiting = waitingUpdates(logs);
  const started = formatDateTime(run.startedAt ?? run.createdAt, i18n.language);
  // Stop was pressed, here or in the close dialog: the runner says so in its log.
  const stopping = stop.isSuccess || logs.some((log) => log.key === "stopping");

  const copyReport = async () => {
    const report = buildReport({ detail, logs, t: (key, values) => t(key, values ?? {}), when: started });
    setCopied(await copyText(report));
  };

  return (
    <>
      <header className="mb-6 flex flex-wrap items-start justify-between gap-4">
        <div>
          <h1 className="flex items-center gap-3 text-2xl font-semibold tracking-tight">
            {t(`runs.kind.${run.kind}`)}
            <StatusBadge status={run.status} />
          </h1>
          <p className="mt-1 text-sm text-muted-foreground">{t("runs.detail.started", { when: started })}</p>
        </div>
        {finished ? (
          <Button variant="outline" onClick={() => void copyReport()}>
            {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
            {copied ? t("runs.summary.copied") : t("runs.summary.copy")}
          </Button>
        ) : (
          <div className="flex max-w-sm flex-col items-end gap-1.5">
            <Button variant="destructive" disabled={stopping || stop.isPending} onClick={() => stop.mutate()}>
              <Square aria-hidden="true" />
              {stopping ? t("runs.live.stopping") : t("runs.live.stop")}
            </Button>
            <p className="text-right text-xs text-muted-foreground">{t("runs.live.stopNote")}</p>
          </div>
        )}
      </header>
      {stop.error ? <ErrorNote error={stop.error} /> : null}

      <ul className="flex flex-col gap-4">
        {detail.sites.map((runSite) => (
          <RunSiteCard
            key={runSite.siteId}
            runSite={runSite}
            site={sites.data?.find((site) => site.id === runSite.siteId)}
            logs={logs.filter((log) => log.siteId === runSite.siteId)}
            waiting={waiting.get(runSite.siteId)}
            isCheck={isCheck}
          />
        ))}
      </ul>
    </>
  );
}
