import { useQuery } from "@tanstack/react-query";
import { LoaderCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link, NavLink, Outlet, useMatch } from "react-router";

import { Mono } from "@/components/Mono";
import { SetupReminder } from "@/features/onboarding/SetupReminder";
import { useActiveRun } from "@/features/runs/queries";
import { needsAttention, siteState, stateTone } from "@/features/sites/filter";
import { useSites } from "@/features/sites/queries";
import { api, type Site } from "@/lib/api";
import { displayUrl } from "@/lib/format";
import { cn } from "@/lib/utils";

import { NAV_GROUPS } from "./navigation";

const DOT = {
  danger: "bg-danger",
  warning: "bg-warning",
  success: "bg-success",
  neutral: "bg-muted-foreground/40",
} as const;

/** The open site, shown above the menu while one of its pages is open. */
function SiteContext({ site }: { site: Site }) {
  return (
    <div className="mx-3 mb-3 rounded-lg border bg-background/40 px-3 py-2.5">
      <p className="flex items-center gap-2 text-sm font-medium">
        <span className={cn("size-2 shrink-0 rounded-full", DOT[stateTone(siteState(site))])} aria-hidden="true" />
        <span className="truncate">{site.name}</span>
      </p>
      <p className="mt-0.5 truncate text-xs text-muted-foreground">
        <Mono>
          {site.connectionMode === "ssh" && site.sshUser && site.sshHost
            ? `${site.sshUser}@${site.sshHost}`
            : displayUrl(site.url)}
        </Mono>
      </p>
    </div>
  );
}

export function AppShell() {
  const { t } = useTranslation();
  const version = useQuery({ queryKey: ["app-version"], queryFn: api.appVersion, staleTime: Infinity });
  const sites = useSites();
  const active = useActiveRun();
  const flagged = (sites.data ?? []).filter(needsAttention).length;
  const siteMatch = useMatch("/sites/:id/*");
  const openSite = sites.data?.find((site) => site.id === siteMatch?.params.id);

  return (
    <div className="flex h-screen bg-background text-foreground">
      <aside className="flex w-60 shrink-0 flex-col border-r bg-sidebar text-sidebar-foreground">
        <div className="px-5 pt-6 pb-4">
          <p className="text-lg font-semibold tracking-tight">{t("app.name")}</p>
          <p className="mt-1 text-xs text-muted-foreground">{t("app.tagline")}</p>
        </div>

        {openSite ? <SiteContext site={openSite} /> : null}

        <nav aria-label={t("nav.label")} className="flex flex-1 flex-col gap-4 px-3">
          {NAV_GROUPS.map((group, index) => (
            <ul key={index} className="flex flex-col gap-0.5">
              {group.map(({ path, labelKey, icon: Icon }) => (
                <li key={path}>
                  <NavLink
                    to={path}
                    end={path === "/"}
                    className={({ isActive }) =>
                      cn(
                        "relative flex items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium outline-none transition-colors",
                        "hover:bg-sidebar-accent/60 hover:text-sidebar-accent-foreground focus-visible:ring-3 focus-visible:ring-ring/50",
                        isActive
                          ? "bg-sidebar-accent text-sidebar-accent-foreground before:absolute before:inset-y-2 before:left-0 before:w-0.5 before:rounded-full before:bg-sidebar-primary"
                          : "text-muted-foreground",
                      )
                    }
                  >
                    <Icon className="size-4 shrink-0" aria-hidden="true" />
                    <span className="flex-1">{t(`nav.${labelKey}`)}</span>
                    {labelKey === "sites" && flagged > 0 ? (
                      <span
                        className="rounded-full bg-danger-muted px-1.5 font-mono text-xs font-semibold text-danger-text tabular-nums"
                        title={t("nav.attention", { count: flagged })}
                      >
                        {flagged}
                        <span className="sr-only"> {t("nav.attention", { count: flagged })}</span>
                      </span>
                    ) : null}
                  </NavLink>
                </li>
              ))}
            </ul>
          ))}
        </nav>

        <div className="border-t px-3 py-3">
          {active.data ? (
            <Link
              to={`/runs/${active.data}`}
              className="mb-2 flex items-center gap-2.5 rounded-lg px-3 py-2 text-sm text-sidebar-accent-foreground outline-none hover:bg-sidebar-accent/60 focus-visible:ring-3 focus-visible:ring-ring/50"
            >
              <LoaderCircle className="size-4 shrink-0 animate-spin text-sidebar-primary" aria-hidden="true" />
              <span className="min-w-0 flex-1 font-medium">{t("nav.running")}</span>
              <span className="text-xs text-muted-foreground">{t("nav.runningOpen")}</span>
            </Link>
          ) : null}
          {version.data ? (
            <p className="px-3 text-xs text-muted-foreground">{t("app.version", { version: version.data })}</p>
          ) : null}
        </div>
      </aside>

      <main className="flex-1 overflow-y-auto px-10 py-8">
        <div className="mx-auto max-w-6xl">
          <SetupReminder />
          <Outlet />
        </div>
      </main>
    </div>
  );
}
