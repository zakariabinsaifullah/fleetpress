import { TriangleAlert } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { Badge } from "@/components/ui/badge";
import type { Site } from "@/lib/api";
import { displayUrl } from "@/lib/format";

import { HealthLabel, ModeBadge, StatusLabel } from "./SiteBadges";

export function SiteCard({ site }: { site: Site }) {
  const { t } = useTranslation();

  return (
    <Link
      to={`/sites/${site.id}`}
      className="flex flex-col gap-3 rounded-xl border bg-card p-4 text-card-foreground outline-none transition-colors hover:bg-accent/50 focus-visible:ring-3 focus-visible:ring-ring/50"
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="truncate font-medium">{site.name}</h2>
          <p className="truncate text-sm text-muted-foreground">{displayUrl(site.url)}</p>
        </div>
        <ModeBadge mode={site.connectionMode} />
      </div>

      <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
        <StatusLabel status={site.connectionStatus} />
        <HealthLabel site={site} />
        {site.wpVersion ? (
          <span className="text-xs text-muted-foreground">{t("sites.wpVersion", { version: site.wpVersion })}</span>
        ) : null}
        {site.updatesCount > 0 ? <Badge>{t("sites.updates", { count: site.updatesCount })}</Badge> : null}
      </div>

      {site.needsAttention === "interrupted" || site.needsAttention === "broken" ? (
        <p className="flex items-center gap-1.5 text-xs text-amber-700 dark:text-amber-400">
          <TriangleAlert className="size-3.5 shrink-0" aria-hidden="true" />
          {t(`sites.attention.${site.needsAttention}`)}
        </p>
      ) : null}

      {site.tags.length > 0 ? (
        <ul className="flex flex-wrap gap-1.5">
          {site.tags.map((tag) => (
            <li key={tag}>
              <Badge variant="secondary">{tag}</Badge>
            </li>
          ))}
        </ul>
      ) : null}
    </Link>
  );
}
