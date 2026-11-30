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
  return <Badge variant={VARIANT[status]}>{t(`runs.status.${status}`)}</Badge>;
}
