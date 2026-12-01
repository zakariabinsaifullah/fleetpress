import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

/**
 * Rows of "what it is / how it is / what you can do", two columns on wide windows.
 * Put it inside a `Panel` with `flush`: the panel clips the last row's bottom line.
 */
export function ActionGrid({ children, className }: { children: ReactNode; className?: string }) {
  return <div className={cn("-mb-px grid md:grid-cols-2", className)}>{children}</div>;
}

const TONES = {
  default: "text-foreground",
  success: "text-success-text",
  warning: "text-warning-text",
  danger: "text-danger-text",
  muted: "text-muted-foreground",
} as const;

interface ActionRowProps {
  icon: LucideIcon;
  label: ReactNode;
  value: ReactNode;
  caption?: ReactNode;
  tone?: keyof typeof TONES;
  /** A small outline button, usually. */
  action?: ReactNode;
}

export function ActionRow({ icon: Icon, label, value, caption, tone = "default", action }: ActionRowProps) {
  return (
    <div className="grid grid-cols-[minmax(7.5rem,9rem)_1fr_auto] items-center gap-3 border-b px-4 py-2.5 text-sm md:odd:border-r">
      <span className="flex min-w-0 items-center gap-2 text-muted-foreground">
        <Icon className="size-4 shrink-0" aria-hidden="true" />
        <span className="truncate text-foreground">{label}</span>
      </span>
      <span className="min-w-0">
        <span className={cn("block truncate", TONES[tone])}>{value}</span>
        {caption ? <span className="block truncate text-xs text-muted-foreground">{caption}</span> : null}
      </span>
      <span className="shrink-0">{action}</span>
    </div>
  );
}
