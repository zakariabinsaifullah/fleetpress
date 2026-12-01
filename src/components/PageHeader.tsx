import type { ReactNode } from "react";

interface PageHeaderProps {
  title: ReactNode;
  /** A short muted line next to the title, such as an address or a count. */
  context?: ReactNode;
  /** A longer explanation under the title. */
  description?: string;
  /** Buttons on the right. */
  actions?: ReactNode;
}

/** The top of a page: title and context on one line, actions on the right. */
export function PageHeader({ title, context, description, actions }: PageHeaderProps) {
  return (
    <header className="mb-6 flex flex-wrap items-start justify-between gap-x-6 gap-y-3">
      <div className="min-w-0">
        <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
          {context ? <p className="text-sm text-muted-foreground">{context}</p> : null}
        </div>
        {description ? <p className="mt-1 max-w-prose text-sm text-muted-foreground">{description}</p> : null}
      </div>
      {actions ? <div className="flex shrink-0 flex-wrap items-center gap-2">{actions}</div> : null}
    </header>
  );
}
