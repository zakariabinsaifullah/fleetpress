import { Sparkles } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link, useLocation } from "react-router";

import { Button } from "@/components/ui/button";
import { useSettings } from "@/features/settings/useSettings";
import { useSites } from "@/features/sites/queries";

import { setupUnfinished } from "./setup";

/** A slim reminder above every page until first-run setup is finished or skipped. */
export function SetupReminder() {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const settings = useSettings();
  const sites = useSites();
  if (pathname === "/welcome" || !settings.data || !sites.data || !setupUnfinished(settings.data, sites.data)) {
    return null;
  }
  return (
    <div className="mb-6 flex flex-wrap items-center gap-3 rounded-lg border bg-muted/40 px-4 py-2.5 text-sm">
      <Sparkles className="size-4 shrink-0 text-primary" aria-hidden="true" />
      <p className="min-w-0 flex-1">{t("welcome.reminder")}</p>
      <Button size="sm" asChild>
        <Link to="/welcome">{t("welcome.continue")}</Link>
      </Button>
    </div>
  );
}
