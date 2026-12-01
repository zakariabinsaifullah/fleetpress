import { Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import type { Site } from "@/lib/api";
import { displayUrl, formatRelative } from "@/lib/format";
import { cn } from "@/lib/utils";

import { ModeBadge, StateMarker, StatusPill } from "./SiteBadges";

export function SiteCard({ site, onDelete }: { site: Site; onDelete: (site: Site) => void }) {
  const { t, i18n } = useTranslation();
  const meta = [
    site.wpVersion ? t("sites.wpVersion", { version: site.wpVersion }) : null,
    site.lastCheckedAt ? t("sites.checked", { when: formatRelative(site.lastCheckedAt, i18n.language) }) : null,
  ].filter((part): part is string => part !== null);

  return (
    <div className="relative">
      <Link
        to={`/sites/${site.id}`}
        className={cn(
          "relative flex h-full min-h-36 flex-col gap-3 overflow-hidden rounded-xl border bg-card p-4 text-card-foreground outline-none transition-colors hover:bg-accent/40 focus-visible:ring-3 focus-visible:ring-ring/50",
        )}
      >
        <StateMarker site={site} className="top-4 h-10" />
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
          <div className="mt-auto flex flex-wrap items-center justify-between gap-2 pr-9 text-xs text-muted-foreground">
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
      <Button
        size="icon-sm"
        variant="ghost"
        className="absolute right-3 bottom-3 text-muted-foreground hover:text-destructive"
        aria-label={t("sites.deleteSite", { name: site.name })}
        title={site.lockedByRunId !== null ? t("errors.site_busy.message") : t("sites.deleteSite", { name: site.name })}
        disabled={site.lockedByRunId !== null}
        onClick={() => onDelete(site)}
      >
        <Trash2 aria-hidden="true" />
      </Button>
    </div>
  );
}
