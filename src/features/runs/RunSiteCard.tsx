import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import type { Change, RunLog, RunSite, Site } from "@/lib/api";
import { formatDuration } from "@/lib/format";

import { HealthCompare } from "./HealthCompare";
import { LogLines } from "./LogLines";
import { RecoveryCard } from "./RecoveryCard";
import { changeText, groupChanges, isFinished, leftBroken, progress, siteNote, type Translate } from "./results";
import { StatusBadge } from "./StatusBadge";

function Changes({ title, changes, t }: { title: string; changes: Change[]; t: Translate }) {
  if (changes.length === 0) {
    return null;
  }
  return (
    <div>
      <h4 className="text-sm font-medium">{title}</h4>
      <ul className="mt-1 list-disc pl-5 text-sm">
        {changes.map((change) => (
          <li key={`${change.kind}-${change.slug}`}>{changeText(change, t)}</li>
        ))}
      </ul>
    </div>
  );
}

interface RunSiteCardProps {
  runSite: RunSite;
  /** The site as it is now; missing if it was deleted since. */
  site: Site | undefined;
  logs: RunLog[];
  /** How many updates a check found waiting, if the run looked. */
  waiting: number | undefined;
  isCheck: boolean;
}

/** One site's part in a run: live progress while it runs, results once it has finished. */
export function RunSiteCard({ runSite, site, logs, waiting, isCheck }: RunSiteCardProps) {
  const { t, i18n } = useTranslation();
  const tr: Translate = (key, values) => t(key, values ?? {});
  const finished = isFinished(runSite.status);
  const running = runSite.status === "running";
  const groups = groupChanges(runSite.changes);
  const note = siteNote(runSite, tr);
  const percent = Math.round(progress(runSite) * 100);
  const nothingChanged = finished && !note && (runSite.changes ?? []).length === 0 && !isCheck;
  const took =
    finished && runSite.startedAt && runSite.finishedAt
      ? formatDuration(runSite.startedAt, runSite.finishedAt, i18n.language)
      : null;
  let stepText: ReactNode = null;
  if (running && runSite.currentStep) {
    stepText = t(`runs.step.${runSite.currentStep}`, { defaultValue: "" });
  } else if (runSite.status === "queued") {
    stepText = t("runs.live.waiting");
  }

  return (
    <li className="overflow-hidden rounded-xl border bg-card px-4 pb-4">
      <div className="-mx-4 flex items-center justify-between gap-3 border-b px-4 py-2.5">
        <h3 className="flex min-w-0 items-baseline gap-2 truncate font-medium">
          {site ? (
            <Link className="underline-offset-4 hover:underline" to={`/sites/${site.id}`}>
              {runSite.siteName}
            </Link>
          ) : (
            runSite.siteName
          )}
          {took ? (
            <span className="text-xs font-normal text-muted-foreground">
              {t("runs.detail.took", { duration: took })}
            </span>
          ) : null}
        </h3>
        <StatusBadge status={runSite.status} />
      </div>

      {finished ? null : (
        <div className="mt-3">
          <div
            role="progressbar"
            aria-label={t("runs.live.progress", { name: runSite.siteName })}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent}
            className="h-1.5 overflow-hidden rounded-full bg-muted"
          >
            <div className="h-full rounded-full bg-primary transition-[width]" style={{ width: `${percent}%` }} />
          </div>
          {stepText ? <p className="mt-1.5 text-xs text-muted-foreground">{stepText}</p> : null}
        </div>
      )}

      {finished ? (
        <div className="mt-3 flex flex-col gap-3">
          {note ? <p className="text-sm">{note}</p> : null}
          {nothingChanged ? <p className="text-sm text-muted-foreground">{t("runs.summary.nothing")}</p> : null}
          {isCheck && waiting !== undefined ? (
            <p className="text-sm">
              {waiting === 0 ? t("runs.summary.upToDate") : t("runs.summary.waiting", { count: waiting })}
            </p>
          ) : null}
          <Changes title={t("runs.summary.updated")} changes={groups.updated} t={tr} />
          <Changes title={t("runs.summary.rolledBack")} changes={groups.rolledBack} t={tr} />
          <Changes title={t("runs.summary.failed")} changes={groups.failed} t={tr} />
          <Changes title={t("runs.summary.attention")} changes={groups.attention} t={tr} />
          <Changes title={t("runs.summary.leftAlone")} changes={groups.leftAlone} t={tr} />
          {runSite.beforeHealth || runSite.afterHealth ? (
            <HealthCompare before={runSite.beforeHealth} after={runSite.afterHealth} single={isCheck} />
          ) : null}
          {leftBroken(runSite) ? <RecoveryCard site={site} runSite={runSite} /> : null}
        </div>
      ) : null}

      {logs.length > 0 ? (
        // Open while the site is being worked on; folded away once there are results to read.
        <details className="mt-3" open={running || undefined}>
          <summary className="cursor-pointer text-sm text-muted-foreground">{t("runs.summary.log")}</summary>
          <div className="mt-2">
            <LogLines logs={logs} />
          </div>
        </details>
      ) : null}
    </li>
  );
}
