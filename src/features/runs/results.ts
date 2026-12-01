import type { Change, HealthReport, RunDetail, RunLog, RunSite, RunStatus } from "@/lib/api";

/** Looks up a translation. Kept narrow so this file can be tested without React. */
export type Translate = (key: string, values?: Record<string, string | number>) => string;

/** The steps a site goes through, in order. Not every run does every step. */
export const STEP_ORDER = [
  "lock",
  "connect",
  "health_before",
  "inventory",
  "backup_db",
  "core",
  "plugins",
  "themes",
  "translations",
  "cache",
  "health_after",
  "done",
] as const;

export function isFinished(status: RunStatus): boolean {
  return status !== "queued" && status !== "running";
}

/** How far along a site is, from 0 to 1. */
export function progress(site: Pick<RunSite, "status" | "currentStep">): number {
  if (site.status === "queued") {
    return 0;
  }
  if (isFinished(site.status)) {
    return 1;
  }
  const index = STEP_ORDER.findIndex((step) => step === site.currentStep);
  return index < 0 ? 0 : index / (STEP_ORDER.length - 1);
}

export interface GroupedChanges {
  updated: Change[];
  rolledBack: Change[];
  failed: Change[];
  /** Updates that exist but could not be installed: a licence is needed, or the site is too old. */
  attention: Change[];
  /** On the site's "never update" list. */
  leftAlone: Change[];
}

export function groupChanges(changes: Change[] | null): GroupedChanges {
  const of = (...outcomes: Change["outcome"][]) =>
    (changes ?? []).filter((change) => outcomes.includes(change.outcome));
  return {
    updated: of("updated"),
    rolledBack: of("rolledBack"),
    failed: of("failed"),
    attention: of("blocked", "skipped"),
    leftAlone: of("excluded"),
  };
}

export function changeName(change: Change, t: Translate): string {
  if (change.kind === "core") {
    return t("runs.change.wordpress");
  }
  if (change.kind === "translations") {
    return t("runs.change.translations");
  }
  return change.name || change.slug;
}

const FAILED_REASONS = ["update_failed", "backup_failed", "broke_site", "rollback_failed"];
const SKIPPED_REASONS = ["no_db_backup", "backup_failed", "already_current"];

/** One change in a sentence, for the results list and the report. */
export function changeText(change: Change, t: Translate): string {
  const values = { name: changeName(change, t), from: change.from ?? "", to: change.to ?? "" };
  const reason = change.reason ?? "";
  switch (change.outcome) {
    case "updated":
      return t(change.from && change.to ? "runs.change.updated" : "runs.change.updatedPlain", values);
    case "rolledBack":
      return t(reason === "broke_site_disabled" ? "runs.change.rolledBackDisabled" : "runs.change.rolledBack", values);
    case "failed":
      return t(`runs.change.failed.${FAILED_REASONS.includes(reason) ? reason : "update_failed"}`, values);
    case "blocked":
      return t(`runs.change.blocked.${reason === "licence" ? "licence" : "requirements"}`, values);
    case "excluded":
      return t("runs.change.excluded", values);
    case "skipped":
      return t(`runs.change.skipped.${SKIPPED_REASONS.includes(reason) ? reason : "backup_failed"}`, values);
  }
}

const SITE_NOTES = ["unhealthy_before", "locked", "site_gone", "core_broke_site", "left_broken", "test_site_failed"];

/**
 * Why a site was skipped or failed, in a sentence. `null` when its changes say it all.
 * `error` is one of the runner's own reasons or a backend error code.
 */
export function siteNote(site: Pick<RunSite, "status" | "error">, t: Translate): string | null {
  if (site.status === "interrupted") {
    return t("runs.siteNote.interrupted");
  }
  if (site.status === "stopped") {
    return t("runs.siteNote.stopped");
  }
  if (site.error === null) {
    return null;
  }
  if (SITE_NOTES.includes(site.error)) {
    return t(`runs.siteNote.${site.error}`);
  }
  const translated = t(`errors.${site.error}.message`);
  return translated === `errors.${site.error}.message` ? t("runs.siteNote.other") : translated;
}

/** How many updates each site had waiting, as the run found them. */
export function waitingUpdates(logs: RunLog[]): Map<string, number> {
  const waiting = new Map<string, number>();
  for (const log of logs) {
    if (log.siteId === null) {
      continue;
    }
    if (log.key === "inventoryNone") {
      waiting.set(log.siteId, 0);
    } else if (log.key === "inventoryFound" && typeof log.params?.count === "number") {
      waiting.set(log.siteId, log.params.count);
    }
  }
  return waiting;
}

/** Whether the run left this site not loading. */
export function leftBroken(site: Pick<RunSite, "afterHealth" | "error">): boolean {
  return site.afterHealth?.level === "fail" || site.error === "core_broke_site" || site.error === "left_broken";
}

/** The change most likely to have broken the site: the last one that failed, else the last one made. */
export function culprit(changes: Change[] | null): Change | null {
  const made = (changes ?? []).filter((change) => change.outcome === "failed" || change.outcome === "updated");
  const failed = made.filter((change) => change.outcome === "failed" && change.backup !== null);
  return failed.at(-1) ?? made.at(-1) ?? null;
}

function healthWord(report: HealthReport | null, t: Translate): string {
  return report ? t(`sites.health.${report.level}`) : t("runs.summary.notChecked");
}

interface ReportInput {
  detail: RunDetail;
  logs: RunLog[];
  t: Translate;
  /** When the run started, already formatted for the reader. */
  when: string;
}

/** A plain-text summary of a run that can be pasted into an email to a client. */
export function buildReport({ detail, logs, t, when }: ReportInput): string {
  const isCheck = detail.run.kind === "check";
  const waiting = waitingUpdates(logs);
  const lines = [t(isCheck ? "runs.report.titleCheck" : "runs.report.titleUpdate"), t("runs.report.date", { when })];

  for (const site of detail.sites) {
    lines.push("", t("runs.report.site", { name: site.siteName, status: t(`runs.status.${site.status}`) }));
    const note = siteNote(site, t);
    if (note) {
      lines.push(note);
    }
    const groups = groupChanges(site.changes);
    const sections: [string, Change[]][] = [
      ["runs.summary.updated", groups.updated],
      ["runs.summary.rolledBack", groups.rolledBack],
      ["runs.summary.failed", groups.failed],
      ["runs.summary.attention", groups.attention],
      ["runs.summary.leftAlone", groups.leftAlone],
    ];
    for (const [title, changes] of sections) {
      if (changes.length > 0) {
        lines.push(`${t(title)}:`, ...changes.map((change) => `- ${changeText(change, t)}`));
      }
    }
    const count = waiting.get(site.siteId);
    if (isCheck && count !== undefined) {
      lines.push(count === 0 ? t("runs.summary.upToDate") : t("runs.summary.waiting", { count }));
    }
    if (site.beforeHealth && site.afterHealth) {
      const values = { before: healthWord(site.beforeHealth, t), after: healthWord(site.afterHealth, t) };
      lines.push(t("runs.report.health", values));
    } else if (site.beforeHealth) {
      lines.push(t("runs.report.healthOnly", { level: healthWord(site.beforeHealth, t) }));
    }
    for (const reason of (site.afterHealth ?? site.beforeHealth)?.reasons ?? []) {
      lines.push(`- ${t(`runs.healthReason.${reason.code}`, { url: reason.url })}`);
    }
  }
  return `${lines.join("\n")}\n`;
}
