import { useQuery } from "@tanstack/react-query";
import { ShieldAlert, ShieldCheck } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { Mono } from "@/components/Mono";
import { Panel } from "@/components/Panel";
import { Button } from "@/components/ui/button";
import type { InstallPreset } from "@/features/runs/RunSetup";
import { api } from "@/lib/api";

/** Dashboard: installed plugin and theme versions with known vulnerabilities. */
export function SecurityPanel({ enabled }: { enabled: boolean }) {
  const { t } = useTranslation();
  const alerts = useQuery({
    queryKey: ["security-alerts"],
    queryFn: api.securityAlerts,
    enabled,
    staleTime: 60 * 60 * 1000,
  });
  if (!enabled) {
    return null;
  }
  const found = alerts.data ?? [];
  const siteIds = [...new Set(found.filter((item) => item.fixedIn).map((item) => item.siteId))];

  return (
    <Panel title={t("dashboard.security.title")} className="mt-4">
      {alerts.isPending ? <p className="text-sm text-muted-foreground">{t("dashboard.security.checking")}</p> : null}
      {alerts.error ? <ErrorNote error={alerts.error} /> : null}
      {alerts.data && found.length === 0 ? (
        <p className="flex items-center gap-2 text-sm text-success-text">
          <ShieldCheck className="size-4" aria-hidden="true" />
          {t("dashboard.security.none")}
        </p>
      ) : null}
      {found.length > 0 ? (
        <div className="flex flex-col gap-3 text-sm">
          <ul className="flex flex-col gap-2">
            {found.map((item) => (
              <li key={`${item.siteId}:${item.kind}:${item.slug}:${item.title}`} className="flex items-start gap-2">
                <ShieldAlert className="mt-0.5 size-4 shrink-0 text-danger" aria-hidden="true" />
                <span>
                  <Link to={`/sites/${item.siteId}`} className="font-medium hover:underline">
                    {item.siteName}
                  </Link>
                  {": "}
                  {item.name} <Mono className="text-xs">{item.version}</Mono>
                  <span className="block text-muted-foreground">{item.title}</span>
                  <span className="block text-xs">
                    {item.fixedIn
                      ? t("dashboard.security.fixedIn", { version: item.fixedIn })
                      : t("dashboard.security.noFix")}
                  </span>
                </span>
              </li>
            ))}
          </ul>
          {siteIds.length > 0 ? (
            <div>
              <Button size="sm" asChild>
                <Link to="/runs" state={{ install: true, siteIds } satisfies InstallPreset}>
                  {t("dashboard.security.install", { count: siteIds.length })}
                </Link>
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}
    </Panel>
  );
}
