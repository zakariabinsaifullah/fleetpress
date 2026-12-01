import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { Badge } from "@/components/ui/badge";
import type { Site } from "@/lib/api";
import { displayUrl, formatRelative } from "@/lib/format";
import { cn } from "@/lib/utils";

import { siteState, stateTone, type StateTone } from "./filter";
import { ModeBadge, StatusPill } from "./SiteBadges";

/** A thin coloured edge, so a site in trouble stands out in a long list. */
const EDGE: Record<StateTone, string> = {
  danger: "border-l-danger",
  warning: "border-l-warning",
  success: "border-l-transparent",
  neutral: "border-l-transparent",
};

export function SiteCard({ site }: { site: Site }) {
  const { t, i18n } = useTranslation();
  const tone = stateTone(siteState(site));
  const meta = [
    site.wpVersion ? t("sites.wpVersion", { version: site.wpVersion }) : null,
    site.lastCheckedAt ? t("sites.checked", { when: formatRelative(site.lastCheckedAt, i18n.language) }) : null,
  ].filter((part): part is string => part !== null);

  return (
    <Link
      to={`/sites/${site.id}`}
      className={cn(
        "flex flex-col gap-3 rounded-xl border border-l-4 bg-card p-4 text-card-foreground outline-none transition-colors hover:bg-accent/40 focus-visible:ring-3 focus-visible:ring-ring/50",
        EDGE[tone],
      )}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="truncate font-medium">{site.name}</h2>
          <p className="truncate text-sm text-muted-foreground">{displayUrl(site.url)}</p>
        </div>
        <ModeBadge mode={site.connectionMode} />
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <StatusPill site={site} />
        {site.updatesCount > 0 ? (
          <Badge variant="secondary">{t("sites.updates", { count: site.updatesCount })}</Badge>
        ) : null}
      </div>

      {meta.length > 0 || site.tags.length > 0 ? (
        <div className="mt-auto flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
          <span>{meta.join(" · ")}</span>
          {site.tags.length > 0 ? (
            <ul className="flex flex-wrap gap-1.5">
              {site.tags.map((tag) => (
                <li key={tag}>
                  <Badge variant="outline" className="font-normal">
                    {tag}
                  </Badge>
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      ) : null}
    </Link>
  );
}
