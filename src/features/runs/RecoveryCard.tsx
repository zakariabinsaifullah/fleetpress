import { CircleCheck, LifeBuoy } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import type { HealthReport, RunSite, Site } from "@/lib/api";

import { useRecovery, useRunBackups } from "./queries";
import { changeName, changeText, culprit, type Translate } from "./results";

function Outcome({ report }: { report: HealthReport | undefined }) {
  const { t } = useTranslation();
  if (!report) {
    return null;
  }
  return report.level === "fail" ? (
    <p role="status" className="text-sm">
      {t("runs.recovery.stillBroken")}
    </p>
  ) : (
    <p role="status" className="flex items-center gap-2 text-sm">
      <CircleCheck className="size-4 shrink-0 text-emerald-600" aria-hidden="true" />
      {t("runs.recovery.fixed")}
    </p>
  );
}

/**
 * Shown when a run left a site not loading: what changed last, and ways back, in order.
 * `site` is missing when the site has since been deleted from FleetPress.
 */
export function RecoveryCard({ site, runSite }: { site: Site | undefined; runSite: RunSite }) {
  const { t } = useTranslation();
  const tr: Translate = (key, values) => t(key, values ?? {});
  const backups = useRunBackups(runSite.runId, runSite.siteId);
  const { restore, disable } = useRecovery(runSite.siteId);
  const last = culprit(runSite.changes);
  const isCore = last?.kind === "core";
  const backup = backups.data?.find(
    (candidate) =>
      candidate.location === last?.backup && candidate.status !== "deleted" && candidate.status !== "missing",
  );
  // Switching a plugin off on a site that is down needs a way in that does not load WordPress's plugins.
  const canDisable = site?.connectionMode === "ssh" || site?.capabilities?.rescue === true;
  const busy = restore.isPending || disable.isPending;
  const isSsh = site?.connectionMode === "ssh";
  const version = last?.from ?? "";
  const backupPath = last?.backup ?? "";

  return (
    <section
      aria-label={t("runs.recovery.title", { name: runSite.siteName })}
      className="flex flex-col gap-3 rounded-lg border border-destructive/50 bg-destructive/5 p-4"
    >
      <div className="flex items-start gap-3">
        <LifeBuoy className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden="true" />
        <div className="min-w-0">
          <h4 className="font-medium">{t("runs.recovery.title", { name: runSite.siteName })}</h4>
          <p className="mt-1 text-sm text-muted-foreground">{t("runs.recovery.intro")}</p>
          {last ? (
            <p className="mt-1 text-sm">{t("runs.recovery.lastChange", { change: changeText(last, tr) })}</p>
          ) : null}
        </div>
      </div>

      {last && !isCore && site ? (
        <div className="flex flex-col gap-2">
          <div className="flex flex-wrap gap-2">
            <Button disabled={busy || !backup} onClick={() => backup && restore.mutate(backup.id)}>
              {restore.isPending
                ? t("runs.recovery.rollingBack")
                : t("runs.recovery.rollBack", { name: changeName(last, tr), version })}
            </Button>
            {last.kind === "plugin" ? (
              <Button variant="outline" disabled={busy || !canDisable} onClick={() => disable.mutate(last.slug)}>
                {disable.isPending
                  ? t("runs.recovery.disabling")
                  : t("runs.recovery.disable", { name: changeName(last, tr) })}
              </Button>
            ) : null}
          </div>
          {backups.isSuccess && !backup ? (
            <p className="text-sm text-muted-foreground">{t("runs.recovery.noBackup")}</p>
          ) : null}
          {last.kind === "plugin" && !canDisable ? (
            <p className="text-sm text-muted-foreground">{t("runs.recovery.disableSshOnly")}</p>
          ) : null}
          {restore.error ? <ErrorNote error={restore.error} /> : null}
          {disable.error ? <ErrorNote error={disable.error} /> : null}
          <Outcome report={restore.data ?? disable.data} />
        </div>
      ) : null}

      {isCore ? (
        <div className="text-sm">
          <p className="font-medium">{t("runs.recovery.core")}</p>
          {isSsh ? (
            <ol className="mt-1 flex list-decimal flex-col gap-1 pl-5">
              <li>{t("runs.recovery.coreSteps.ssh1")}</li>
              <li className="break-words">{t("runs.recovery.coreSteps.ssh2", { version })}</li>
              <li className="break-words">{t("runs.recovery.coreSteps.ssh3", { backup: backupPath })}</li>
            </ol>
          ) : (
            <>
              <ol className="mt-1 flex list-decimal flex-col gap-1 pl-5">
                <li>{t("runs.recovery.coreSteps.plugin1")}</li>
                <li className="break-words">{t("runs.recovery.coreSteps.plugin2", { backup: backupPath })}</li>
              </ol>
              <p className="mt-2 text-muted-foreground">{t("runs.recovery.coreSteps.sshOnly")}</p>
            </>
          )}
        </div>
      ) : null}

      <details className="text-sm">
        <summary className="cursor-pointer font-medium">{t("runs.recovery.manual")}</summary>
        <ol className="mt-2 flex list-decimal flex-col gap-1 pl-5 text-muted-foreground">
          <li>{t("runs.recovery.manualSteps.email")}</li>
          <li>{t("runs.recovery.manualSteps.rename")}</li>
          <li>{t("runs.recovery.manualSteps.host")}</li>
        </ol>
      </details>
    </section>
  );
}
