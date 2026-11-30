import { Plug, Terminal } from "lucide-react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import type { ConnectionMode, ConnectionStatus, Site } from "@/lib/api";
import { cn } from "@/lib/utils";

import { healthLevel, type HealthLevel } from "./filter";

/** SSH or Plugin, with the jargon explained on hover. */
export function ModeBadge({ mode }: { mode: ConnectionMode }) {
  const { t } = useTranslation();
  const Icon = mode === "ssh" ? Terminal : Plug;
  return (
    <Badge variant="outline" title={t(`sites.modeHint.${mode}`)}>
      <Icon aria-hidden="true" />
      {t(`sites.mode.${mode}`)}
    </Badge>
  );
}

const DOT_COLOR: Record<HealthLevel | ConnectionStatus, string> = {
  ok: "bg-emerald-500",
  connected: "bg-emerald-500",
  warn: "bg-amber-500",
  fail: "bg-red-500",
  error: "bg-red-500",
  unknown: "bg-muted-foreground/40",
  pending: "bg-muted-foreground/40",
};

/** A coloured dot that always comes with words, so colour is never the only signal. */
function DotLabel({ tone, label }: { tone: keyof typeof DOT_COLOR; label: string }) {
  return (
    <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
      <span className={cn("size-2 shrink-0 rounded-full", DOT_COLOR[tone])} aria-hidden="true" />
      {label}
    </span>
  );
}

export function StatusLabel({ status }: { status: ConnectionStatus }) {
  const { t } = useTranslation();
  return <DotLabel tone={status} label={t(`sites.status.${status}`)} />;
}

export function HealthLabel({ site }: { site: Pick<Site, "lastHealth"> }) {
  const { t } = useTranslation();
  const level = healthLevel(site);
  return <DotLabel tone={level} label={t(`sites.health.${level}`)} />;
}
