import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import type { RunStatus } from "@/lib/api";

const VARIANT: Record<RunStatus, "default" | "secondary" | "destructive" | "outline"> = {
  queued: "outline",
  running: "default",
  succeeded: "secondary",
  partial: "outline",
  failed: "destructive",
  skipped: "outline",
  stopped: "outline",
  interrupted: "destructive",
};

/** A run's or a site's status, in words. */
export function StatusBadge({ status }: { status: RunStatus }) {
  const { t } = useTranslation();
  // No colour animation: a status that changes while the window is in the background
  // must not be left showing a half-finished colour.
  return (
    <Badge variant={VARIANT[status]} className="transition-none">
      {t(`runs.status.${status}`)}
    </Badge>
  );
}
