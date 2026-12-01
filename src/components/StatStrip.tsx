import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

/** A row of figures in one bordered strip, split by dividers. */
export function StatStrip({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <div
      className={cn(
        "grid divide-y overflow-hidden rounded-xl border bg-card sm:grid-cols-2 sm:divide-y-0 lg:auto-cols-fr lg:grid-flow-col lg:grid-cols-none lg:divide-x",
        className,
      )}
    >
      {children}
    </div>
  );
}

interface StatProps {
  label: ReactNode;
  value: ReactNode;
  /** A small unit after the value, such as "%". */
  unit?: ReactNode;
  caption?: ReactNode;
  /** 0–100: draws a thin bar under the value. */
  percent?: number;
  /** A coloured dot before the label. */
  dot?: string;
  className?: string;
}

/** One figure: small label, large value, optional bar and caption. */
export function Stat({ label, value, unit, caption, percent, dot, className }: StatProps) {
  return (
    <div className={cn("min-w-0 px-4 py-3.5", className)}>
      <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
        {dot ? <span className={cn("size-2 shrink-0 rounded-full", dot)} aria-hidden="true" /> : null}
        {label}
      </p>
      <p className="mt-1 truncate font-mono text-2xl font-medium tracking-tight">
        {value}
        {unit ? <span className="ml-0.5 text-sm text-muted-foreground">{unit}</span> : null}
      </p>
      {percent !== undefined ? (
        <div className="mt-2 h-1 overflow-hidden rounded-full bg-muted" aria-hidden="true">
          <div
            className="h-full rounded-full bg-primary"
            style={{ width: `${Math.max(0, Math.min(100, percent))}%` }}
          />
        </div>
      ) : null}
      {caption ? <p className="mt-1.5 truncate text-xs text-muted-foreground">{caption}</p> : null}
    </div>
  );
}
