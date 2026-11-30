import { CircleAlert, CircleCheck, Dot, TriangleAlert, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";

import type { RunLog } from "@/lib/api";
import { cn } from "@/lib/utils";

const LEVELS: Record<RunLog["level"], { icon: LucideIcon; tone: string }> = {
  info: { icon: Dot, tone: "text-muted-foreground" },
  success: { icon: CircleCheck, tone: "text-emerald-600" },
  warning: { icon: TriangleAlert, tone: "text-amber-600" },
  error: { icon: CircleAlert, tone: "text-destructive" },
};

/** A run's log in plain language, with the raw output tucked under "Show technical details". */
export function LogLines({ logs }: { logs: RunLog[] }) {
  const { t } = useTranslation();
  return (
    <ol className="flex flex-col gap-1.5 text-sm">
      {logs.map((log) => {
        const { icon: Icon, tone } = LEVELS[log.level];
        return (
          <li key={log.id} className="flex items-start gap-2">
            <Icon className={cn("mt-0.5 size-4 shrink-0", tone)} aria-hidden="true" />
            <div className="min-w-0">
              {/* Shown in the user's language; the stored English text is the fallback. */}
              <p>{log.key ? t(`runLog.${log.key}`, { ...log.params, defaultValue: log.message }) : log.message}</p>
              {log.detail ? (
                <details className="mt-1 text-muted-foreground">
                  <summary className="cursor-pointer text-xs">{t("common.technicalDetails")}</summary>
                  <pre className="mt-1 max-h-60 overflow-y-auto font-mono text-xs break-words whitespace-pre-wrap">
                    {log.detail}
                  </pre>
                </details>
              ) : null}
            </div>
          </li>
        );
      })}
    </ol>
  );
}
