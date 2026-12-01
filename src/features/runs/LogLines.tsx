import { CircleAlert, CircleCheck, Dot, TriangleAlert, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";

import type { RunLog } from "@/lib/api";
import { formatClock } from "@/lib/format";
import { cn } from "@/lib/utils";

const LEVELS: Record<RunLog["level"], { icon: LucideIcon; tone: string }> = {
  info: { icon: Dot, tone: "text-muted-foreground" },
  success: { icon: CircleCheck, tone: "text-success" },
  warning: { icon: TriangleAlert, tone: "text-warning" },
  error: { icon: CircleAlert, tone: "text-destructive" },
};

/** A run's log in plain language, with the raw output tucked under "Show technical details". */
export function LogLines({ logs }: { logs: RunLog[] }) {
  const { t, i18n } = useTranslation();
  const text = (log: RunLog) =>
    // Shown in the user's language; the stored English text is the fallback.
    log.key ? t(`runLog.${log.key}`, { ...log.params, defaultValue: log.message }) : log.message;
  // Screen readers hear the lines that matter as they arrive (not every "working on…").
  const latest = [...logs].reverse().find((log) => log.level !== "info");
  return (
    <>
      <p aria-live="polite" className="sr-only">
        {latest ? text(latest) : ""}
      </p>
      <ol className="flex flex-col gap-1.5 rounded-lg bg-muted/40 p-3 text-sm">
        {logs.map((log) => {
          const { icon: Icon, tone } = LEVELS[log.level];
          return (
            <li key={log.id} className="flex items-start gap-2">
              <time dateTime={log.ts} className="mt-px shrink-0 font-mono text-xs text-muted-foreground tabular-nums">
                {formatClock(log.ts, i18n.language)}
              </time>
              <Icon className={cn("mt-0.5 size-4 shrink-0", tone)} aria-hidden="true" />
              <div className="min-w-0">
                <p>{text(log)}</p>
                {log.detail ? (
                  <details className="mt-1 text-muted-foreground">
                    <summary className="cursor-pointer text-xs">{t("common.technicalDetails")}</summary>
                    <pre className="mt-1 max-h-60 overflow-y-auto rounded-md bg-background/60 p-2 font-mono text-xs break-words whitespace-pre-wrap">
                      {log.detail}
                    </pre>
                  </details>
                ) : null}
              </div>
            </li>
          );
        })}
      </ol>
    </>
  );
}
