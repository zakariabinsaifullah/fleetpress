import {
  CircleAlert,
  CircleCheck,
  CircleDashed,
  CircleHelp,
  Plug,
  Terminal,
  TriangleAlert,
  type LucideIcon,
} from "lucide-react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import type { ConnectionMode, ConnectionStatus, Site } from "@/lib/api";
import { cn } from "@/lib/utils";

import { healthLevel, type HealthLevel, siteState, stateTone, type StateTone } from "./filter";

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
  ok: "bg-success",
  connected: "bg-success",
  warn: "bg-warning",
  fail: "bg-danger",
  error: "bg-danger",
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

const TONE_CLASS: Record<StateTone, string> = {
  danger: "bg-danger-muted text-danger-text",
  warning: "bg-warning-muted text-warning-text",
  success: "bg-success-muted text-success-text",
  neutral: "bg-muted text-muted-foreground",
};

const TONE_ICON: Record<StateTone, LucideIcon> = {
  danger: CircleAlert,
  warning: TriangleAlert,
  success: CircleCheck,
  neutral: CircleDashed,
};

/** The site's one state, as a tinted pill with an icon and words. */
export function StatusPill({ site }: { site: Pick<Site, "needsAttention" | "lastHealth" | "connectionStatus"> }) {
  const { t } = useTranslation();
  const state = siteState(site);
  const tone = stateTone(state);
  const Icon = state === "unknown" ? CircleHelp : TONE_ICON[tone];
  return (
    <span
      className={cn(
        "inline-flex w-fit shrink-0 items-center gap-1.5 rounded-full px-2.5 py-0.5 text-xs font-medium whitespace-nowrap",
        TONE_CLASS[tone],
      )}
    >
      <Icon className="size-3.5 shrink-0" aria-hidden="true" />
      {t(`sites.state.${state}`)}
    </span>
  );
}

const MARKER_COLOR: Partial<Record<StateTone, string>> = {
  danger: "bg-danger",
  warning: "bg-warning",
};

/**
 * A short rounded bar just inside the left edge of a row or card whose site needs a look.
 * Decoration only: the status pill next to it carries the words.
 */
export function StateMarker({
  site,
  className,
}: {
  site: Pick<Site, "needsAttention" | "lastHealth" | "connectionStatus">;
  className?: string;
}) {
  const color = MARKER_COLOR[stateTone(siteState(site))];
  if (!color) {
    return null;
  }
  return (
    <span
      aria-hidden="true"
      className={cn("pointer-events-none absolute left-1.5 w-1 rounded-full", color, className)}
    />
  );
}
