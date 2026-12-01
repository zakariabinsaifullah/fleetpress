import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { NavLink, Outlet } from "react-router";

import { SetupReminder } from "@/features/onboarding/SetupReminder";
import { api } from "@/lib/api";
import { cn } from "@/lib/utils";

import { NAV_ITEMS } from "./navigation";

export function AppShell() {
  const { t } = useTranslation();
  const version = useQuery({ queryKey: ["app-version"], queryFn: api.appVersion, staleTime: Infinity });

  return (
    <div className="flex h-screen bg-background text-foreground">
      <aside className="flex w-60 shrink-0 flex-col border-r bg-sidebar text-sidebar-foreground">
        <div className="px-5 pt-6 pb-4">
          <p className="text-lg font-semibold tracking-tight">{t("app.name")}</p>
          <p className="mt-1 text-xs text-muted-foreground">{t("app.tagline")}</p>
        </div>

        <nav aria-label={t("nav.label")} className="flex-1 px-3">
          <ul className="flex flex-col gap-1">
            {NAV_ITEMS.map(({ path, labelKey, icon: Icon }) => (
              <li key={path}>
                <NavLink
                  to={path}
                  end={path === "/"}
                  className={({ isActive }) =>
                    cn(
                      "flex items-center gap-3 rounded-lg px-3 py-2 text-sm font-medium outline-none transition-colors",
                      "hover:bg-sidebar-accent hover:text-sidebar-accent-foreground focus-visible:ring-3 focus-visible:ring-ring/50",
                      isActive ? "bg-sidebar-accent text-sidebar-accent-foreground" : "text-muted-foreground",
                    )
                  }
                >
                  <Icon className="size-4 shrink-0" aria-hidden="true" />
                  {t(`nav.${labelKey}`)}
                </NavLink>
              </li>
            ))}
          </ul>
        </nav>

        {version.data ? (
          <p className="px-5 py-4 text-xs text-muted-foreground">{t("app.version", { version: version.data })}</p>
        ) : null}
      </aside>

      <main className="flex-1 overflow-y-auto px-10 py-8">
        <SetupReminder />
        <Outlet />
      </main>
    </div>
  );
}
