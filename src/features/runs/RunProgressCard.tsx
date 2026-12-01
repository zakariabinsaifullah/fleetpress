import { ChevronRight, LoaderCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { cn } from "@/lib/utils";

import { useRun } from "./queries";

/** Sidebar: the run in progress, what it is doing, and how far it is. Opens the run. */
export function RunProgressCard({ runId }: { runId: string }) {
  const { t } = useTranslation();
  const detail = useRun(runId);
  const sites = detail.data?.sites ?? [];
  const total = sites.length;
  const done = sites.filter((site) => site.status !== "queued" && site.status !== "running").length;
  const current = sites.find((site) => site.status === "running");
  const kind = detail.data?.run.kind ?? "check";
  const percent = total > 0 ? Math.round((done / total) * 100) : 0;

  return (
    <Link
      to={`/runs/${runId}`}
      title={t("nav.runningOpen")}
      className="group mb-2 block overflow-hidden rounded-lg border bg-sidebar-accent/40 text-sm outline-none hover:bg-sidebar-accent/70 focus-visible:ring-3 focus-visible:ring-ring/50"
    >
      <span className="flex items-center gap-2.5 px-3 pt-2.5 pb-2">
        <LoaderCircle className="size-4 shrink-0 animate-spin text-sidebar-primary" aria-hidden="true" />
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium text-sidebar-accent-foreground">
            {t(`nav.runningKind.${kind}`)}
          </span>
          <span className="block truncate text-xs text-muted-foreground">
            {total > 0 ? t("nav.runningProgress", { done, total }) : t("nav.runningStarting")}
            {current ? ` · ${current.siteName}` : null}
          </span>
        </span>
        <ChevronRight
          className="size-4 shrink-0 text-muted-foreground transition-transform group-hover:translate-x-0.5"
          aria-hidden="true"
        />
      </span>
      <span
        role="progressbar"
        aria-label={t(`nav.runningKind.${kind}`)}
        aria-valuemin={0}
        aria-valuemax={total}
        aria-valuenow={done}
        className="block h-1 bg-sidebar-border/60"
      >
        <span
          className={cn("block h-full bg-sidebar-primary transition-[width] duration-500", total === 0 && "w-1/12")}
          style={total > 0 ? { width: `${Math.max(percent, 4)}%` } : undefined}
        />
      </span>
    </Link>
  );
}
