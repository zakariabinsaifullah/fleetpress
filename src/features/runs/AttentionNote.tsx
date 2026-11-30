import { TriangleAlert } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { useSiteHistory } from "@/features/sites/queries";
import type { Site } from "@/lib/api";

import { useActiveRun, useStartRun } from "./queries";
import { RecoveryCard } from "./RecoveryCard";
import { leftBroken } from "./results";
import { FIRST_OPTIONS } from "./selection";

/**
 * Shown on a site that a run left in doubt: the app closed mid-update, or the site was
 * not loading afterwards. Offers a check, and the ways back if it is still broken.
 */
export function AttentionNote({ site }: { site: Site }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const start = useStartRun();
  const active = useActiveRun();
  const history = useSiteHistory(site.id);
  if (site.needsAttention === null) {
    return null;
  }
  const broken = site.needsAttention === "broken";
  const lastBroken = broken ? history.data?.find((entry) => leftBroken(entry)) : undefined;

  return (
    <div className="mb-6 flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-3 rounded-lg border border-amber-500/50 bg-amber-500/5 px-4 py-3 text-sm">
        <TriangleAlert className="size-4 shrink-0 text-amber-600" aria-hidden="true" />
        <div className="min-w-0 flex-1">
          <p className="font-medium">
            {broken ? t("runs.attention.brokenTitle") : t("runs.attention.interruptedTitle")}
          </p>
          {broken ? null : <p className="mt-1 text-muted-foreground">{t("runs.attention.interruptedMessage")}</p>}
        </div>
        <Button
          disabled={start.isPending || Boolean(active.data)}
          title={active.data ? t("runs.new.active") : undefined}
          onClick={() =>
            start.mutate(
              { siteIds: [site.id], options: FIRST_OPTIONS },
              { onSuccess: (run) => void navigate(`/runs/${run.id}`) },
            )
          }
        >
          {t("runs.attention.checkNow")}
        </Button>
      </div>
      {start.error ? <ErrorNote error={start.error} /> : null}
      {lastBroken ? <RecoveryCard site={site} runSite={lastBroken} /> : null}
    </div>
  );
}
