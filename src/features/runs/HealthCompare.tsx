import { useTranslation } from "react-i18next";

import { HealthLabel } from "@/features/sites/SiteBadges";
import type { HealthReport } from "@/lib/api";
import { displayUrl } from "@/lib/format";

function Column({ title, report }: { title: string; report: HealthReport | null }) {
  const { t } = useTranslation();
  return (
    <div className="min-w-0">
      {title ? <p className="mb-1 text-xs text-muted-foreground">{title}</p> : null}
      {report ? (
        <>
          <HealthLabel site={{ lastHealth: report }} />
          <ul className="mt-1.5 flex flex-col gap-0.5 text-xs text-muted-foreground">
            {report.pages.map((page) => (
              <li key={page.url} className="truncate">
                {displayUrl(page.url)}
                {" · "}
                {page.status === null
                  ? t("runs.page.noAnswer")
                  : t("runs.page.answered", { status: page.status, ms: page.responseMs })}
              </li>
            ))}
          </ul>
        </>
      ) : (
        <p className="text-xs text-muted-foreground">{t("runs.summary.notChecked")}</p>
      )}
    </div>
  );
}

/** A site's health before and after a run, side by side, with what got worse. */
export function HealthCompare({
  before,
  after,
  single = false,
}: {
  before: HealthReport | null;
  after: HealthReport | null;
  /** A check looks once: show one column, not "before" and an empty "after". */
  single?: boolean;
}) {
  const { t } = useTranslation();
  const reasons = (after ?? before)?.reasons ?? [];
  return (
    <div>
      <h4 className="mb-2 text-sm font-medium">{t("runs.summary.health")}</h4>
      {single ? (
        <Column title="" report={before} />
      ) : (
        <div className="grid grid-cols-2 gap-4">
          <Column title={t("runs.summary.before")} report={before} />
          <Column title={t("runs.summary.after")} report={after} />
        </div>
      )}
      {reasons.length > 0 ? (
        <ul className="mt-2 list-disc pl-5 text-sm">
          {reasons.map((reason) => (
            <li key={`${reason.code}-${reason.url}`}>
              {t(`runs.healthReason.${reason.code}`, { url: displayUrl(reason.url) })}
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
