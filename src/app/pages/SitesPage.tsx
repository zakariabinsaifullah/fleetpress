import { FileUp, Globe, Plus, Search } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { LoadingBlocks } from "@/components/Skeleton";
import { allTags, filterSites, needsAttention, NO_FILTER, type SiteFilter, sortSites } from "@/features/sites/filter";
import { useSites } from "@/features/sites/queries";
import { SiteCard } from "@/features/sites/SiteCard";
import { CONNECTION_MODES } from "@/lib/api";

const MODE_FILTERS = ["all", ...CONNECTION_MODES] as const;

export function SitesPage() {
  const { t } = useTranslation();
  const sites = useSites();
  const [filter, setFilter] = useState<SiteFilter>(NO_FILTER);
  const [attentionOnly, setAttentionOnly] = useState(false);

  const all = sites.data ?? [];
  const tags = allTags(all);
  // A tag filter can outlive its tag (the last site with it was edited or deleted).
  const activeTag = filter.tag !== null && tags.includes(filter.tag) ? filter.tag : null;
  const flagged = all.filter(needsAttention).length;
  // Sites that want a look come first.
  const shown = sortSites(filterSites(all, { ...filter, tag: activeTag })).filter(
    (site) => !attentionOnly || needsAttention(site),
  );

  return (
    <>
      <header className="mb-6 flex items-center justify-between gap-4">
        <h1 className="text-2xl font-semibold tracking-tight">{t("sites.title")}</h1>
        <div className="flex gap-2">
          <Button variant="outline" asChild>
            <Link to="/sites/import">
              <FileUp aria-hidden="true" />
              {t("sites.import")}
            </Link>
          </Button>
          <Button asChild>
            <Link to="/sites/new">
              <Plus aria-hidden="true" />
              {t("sites.add")}
            </Link>
          </Button>
        </div>
      </header>

      {sites.error ? <ErrorNote error={sites.error} /> : null}
      {sites.isPending ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-4">
          <LoadingBlocks count={1} />
          <LoadingBlocks count={1} />
        </div>
      ) : null}

      {sites.data && all.length === 0 ? (
        <div className="flex flex-col items-center gap-3 rounded-xl border border-dashed px-6 py-16 text-center">
          <Globe className="size-8 text-muted-foreground" aria-hidden="true" />
          <h2 className="font-medium">{t("sites.empty.title")}</h2>
          <p className="max-w-sm text-sm text-muted-foreground">{t("sites.empty.message")}</p>
          <Button asChild className="mt-2">
            <Link to="/sites/new">
              <Plus aria-hidden="true" />
              {t("sites.add")}
            </Link>
          </Button>
        </div>
      ) : null}

      {all.length > 0 ? (
        <>
          <div className="mb-4 flex flex-wrap items-center gap-3">
            <div className="relative min-w-64 flex-1">
              <Search
                className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
                aria-hidden="true"
              />
              <Input
                type="search"
                className="pl-8"
                placeholder={t("sites.search")}
                aria-label={t("sites.search")}
                value={filter.query}
                onChange={(event) => setFilter({ ...filter, query: event.target.value })}
              />
            </div>

            {flagged > 0 ? (
              <Button
                size="sm"
                variant={attentionOnly ? "default" : "outline"}
                aria-pressed={attentionOnly}
                onClick={() => setAttentionOnly(!attentionOnly)}
              >
                {t("sites.filter.attentionOnly")}
                <span className="tabular-nums opacity-80">{flagged}</span>
              </Button>
            ) : null}

            <div role="group" aria-label={t("sites.filter.connection")} className="flex gap-1">
              {MODE_FILTERS.map((mode) => (
                <Button
                  key={mode}
                  size="sm"
                  variant={filter.mode === mode ? "default" : "outline"}
                  aria-pressed={filter.mode === mode}
                  onClick={() => setFilter({ ...filter, mode })}
                >
                  {mode === "all" ? t("sites.filter.all") : t(`sites.mode.${mode}`)}
                </Button>
              ))}
            </div>

            {tags.length > 0 ? (
              <select
                aria-label={t("sites.filter.tag")}
                className="h-8 rounded-lg border border-input bg-transparent px-2.5 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 dark:bg-input/30"
                value={activeTag ?? ""}
                onChange={(event) => setFilter({ ...filter, tag: event.target.value || null })}
              >
                <option value="">{t("sites.filter.allTags")}</option>
                {tags.map((tag) => (
                  <option key={tag} value={tag}>
                    {tag}
                  </option>
                ))}
              </select>
            ) : null}
          </div>

          {shown.length === 0 ? (
            <EmptyState icon={Search} message={t("sites.noMatches")} />
          ) : (
            <div className="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-4">
              {shown.map((site) => (
                <SiteCard key={site.id} site={site} />
              ))}
            </div>
          )}
        </>
      ) : null}
    </>
  );
}
