import { useQuery } from "@tanstack/react-query";
import { LoaderCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link, NavLink, Outlet } from "react-router";

import { SetupReminder } from "@/features/onboarding/SetupReminder";
import { useActiveRun } from "@/features/runs/queries";
import { needsAttention } from "@/features/sites/filter";
import { useSites } from "@/features/sites/queries";
import { api } from "@/lib/api";
import { cn } from "@/lib/utils";

import { NAV_ITEMS } from "./navigation";

export function AppShell() {
  const { t } = useTranslation();
  const version = useQuery({ queryKey: ["app-version"], queryFn: api.appVersion, staleTime: Infinity });
  const sites = useSites();
  const active = useActiveRun();
  const flagged = (sites.data ?? []).filter(needsAttention).length;

  return (
    <div className="flex h-screen bg-background text-foreground">
      <aside className="flex w-60 shrink-0 flex-col border-r bg-sidebar text-sidebar-foreground">
        <div className="px-5 pt-6 pb-4">
          <p className="text-lg font-semibold tracking-tight">{t("app.name")}</p>
          <p className="mt-1 text-xs text-muted-foreground">{t("app.tagline")}</p>
        </div>

        <nav aria-label={t("nav.label")} className="flex-1 px-3">
          <ul className="flex flex-col gap-0.5">
            {NAV_ITEMS.map(({ path, labelKey, icon: Icon }) => (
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
                      className="rounded-full bg-danger-muted px-1.5 text-xs font-semibold text-danger-text tabular-nums"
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

          {active.data ? (
            <Link
              to={`/runs/${active.data}`}
              className="mt-4 flex items-center gap-2 rounded-lg border border-sidebar-primary/40 bg-sidebar-accent px-3 py-2 text-sm text-sidebar-accent-foreground outline-none hover:bg-sidebar-accent/70 focus-visible:ring-3 focus-visible:ring-ring/50"
            >
              <LoaderCircle className="size-4 shrink-0 animate-spin" aria-hidden="true" />
              <span className="min-w-0 flex-1">
                <span className="block font-medium">{t("nav.running")}</span>
                <span className="block text-xs opacity-80">{t("nav.runningOpen")}</span>
              </span>
            </Link>
          ) : null}
        </nav>

        {version.data ? (
          <p className="px-5 py-4 text-xs text-muted-foreground">{t("app.version", { version: version.data })}</p>
        ) : null}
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
