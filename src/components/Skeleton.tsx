import { useTranslation } from "react-i18next";

import { cn } from "@/lib/utils";

/** A grey placeholder block that holds the layout while data loads. */
export function Skeleton({ className }: { className?: string }) {
  return <div className={cn("animate-pulse rounded-lg bg-muted", className)} aria-hidden="true" />;
}

/** Placeholders shaped like the content, with a "Loading…" announcement for screen readers. */
export function LoadingBlocks({ count = 3, className }: { count?: number; className?: string }) {
  const { t } = useTranslation();
  return (
    <div role="status" className={cn("flex flex-col gap-3", className)}>
      <span className="sr-only">{t("common.loading")}</span>
      {Array.from({ length: count }, (_, index) => (
        <Skeleton key={index} className="h-20" />
      ))}
    </div>
  );
}
