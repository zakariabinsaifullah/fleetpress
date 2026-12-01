import { CalendarClock, Search, ShieldAlert } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { Panel } from "@/components/Panel";
import { Button } from "@/components/ui/button";
import { useStartRun } from "@/features/runs/queries";
import { FIRST_OPTIONS } from "@/features/runs/selection";
import type { Site } from "@/lib/api";
import { formatDateTime } from "@/lib/format";

import { expiringCertificates, staleSites, STALE_AFTER_DAYS } from "./expiry";

/** Dashboard: certificates about to expire, and sites nobody has checked for a while. */
export function WatchPanel({ sites, busy }: { sites: Site[]; busy: boolean }) {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const start = useStartRun();
  const now = new Date();
  const stale = staleSites(sites, now);
  const expiring = expiringCertificates(sites, now);
  if (stale.length === 0 && expiring.length === 0) {
    return null;
  }

  return (
    <Panel title={t("dashboard.watch.title")} className="mt-4">
      <div className="flex flex-col gap-4 text-sm">
        {expiring.length > 0 ? (
          <div>
            <h3 className="mb-1 flex items-center gap-2 font-medium">
              <ShieldAlert className="size-4 text-warning" aria-hidden="true" />
              {t("dashboard.watch.certificates", { count: expiring.length })}
            </h3>
            <ul className="flex flex-col gap-1">
              {expiring.map(({ site, expiresAt, daysLeft }) => (
                <li key={site.id} className="flex flex-wrap justify-between gap-2">
                  <Link to={`/sites/${site.id}`} className="hover:underline">
                    {site.name}
                  </Link>
                  <span className={daysLeft < 0 ? "text-danger-text" : "text-warning-text"}>
                    {daysLeft < 0
                      ? t("dashboard.watch.expired", { date: formatDateTime(expiresAt, i18n.language) })
                      : t("dashboard.watch.expiresIn", { count: daysLeft })}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        ) : null}
        {stale.length > 0 ? (
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="flex items-center gap-2">
              <CalendarClock className="size-4 text-muted-foreground" aria-hidden="true" />
              {t("dashboard.watch.stale", { count: stale.length, days: STALE_AFTER_DAYS })}
            </p>
            <Button
              size="sm"
              variant="outline"
              disabled={busy || start.isPending}
              onClick={() =>
                start.mutate(
                  { siteIds: stale.map((site) => site.id), options: FIRST_OPTIONS },
                  { onSuccess: (run) => void navigate(`/runs/${run.id}`) },
                )
              }
            >
              <Search aria-hidden="true" />
              {t("dashboard.watch.checkThem", { count: stale.length })}
            </Button>
          </div>
        ) : null}
        {start.error ? <ErrorNote error={start.error} /> : null}
      </div>
    </Panel>
  );
}
