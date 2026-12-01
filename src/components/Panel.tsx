import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

interface PanelProps {
  title?: ReactNode;
  /** Small controls on the right of the title row. */
  actions?: ReactNode;
  children: ReactNode;
  className?: string;
  /** Leave out the body padding, for content that draws its own rows. */
  flush?: boolean;
}

/** A bordered section with a quiet title row. */
export function Panel({ title, actions, children, className, flush = false }: PanelProps) {
  return (
    <section className={cn("overflow-hidden rounded-xl border bg-card text-card-foreground", className)}>
      {title || actions ? (
        <div className="flex min-h-11 items-center justify-between gap-3 border-b px-4 py-2">
          <h2 className="text-sm font-medium">{title}</h2>
          {actions ? <div className="flex items-center gap-1">{actions}</div> : null}
        </div>
      ) : null}
      <div className={flush ? undefined : "p-4"}>{children}</div>
    </section>
  );
}
