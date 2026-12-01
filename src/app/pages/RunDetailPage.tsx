import { ArrowLeft, Check, Copy, Square } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useParams } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/ui/button";
import { LoadingBlocks } from "@/components/Skeleton";
import { useRun, useRunLogs, useStopRun } from "@/features/runs/queries";
import { buildReport, isFinished, waitingUpdates } from "@/features/runs/results";
import { RunDigest } from "@/features/runs/RunDigest";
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
    if (await copyText(report)) {
      setCopied(true);
      // Back to "Copy" after a moment, so a second copy also shows that it worked.
      window.setTimeout(() => setCopied(false), 2000);
    }
  };

  return (
    <>
      <PageHeader
        title={
          <span className="flex items-center gap-3">
            {t(`runs.kind.${run.kind}`)}
            <StatusBadge status={run.status} />
          </span>
        }
        context={t("runs.detail.started", { when: started })}
        description={finished ? undefined : t("runs.live.stopNote")}
        actions={
          finished ? (
            <Button variant="outline" onClick={() => void copyReport()}>
              {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
              {copied ? t("runs.summary.copied") : t("runs.summary.copy")}
            </Button>
          ) : (
            <Button variant="destructive" disabled={stopping || stop.isPending} onClick={() => stop.mutate()}>
              <Square aria-hidden="true" />
              {stopping ? t("runs.live.stopping") : t("runs.live.stop")}
            </Button>
          )
        }
      />
      {stop.error ? <ErrorNote error={stop.error} /> : null}

      {finished && !isCheck ? <RunDigest run={run} sites={detail.sites} /> : null}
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
