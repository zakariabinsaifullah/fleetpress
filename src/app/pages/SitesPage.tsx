import { FileUp, Globe, LayoutGrid, Plus, Rows3, Search } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { EmptyState } from "@/components/EmptyState";
import { PageHeader } from "@/components/PageHeader";
import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { selectClassName } from "@/components/ui/native-select";
import { LoadingBlocks } from "@/components/Skeleton";
import { allTags, filterSites, needsAttention, NO_FILTER, type SiteFilter, sortSitesBy } from "@/features/sites/filter";
import { useSites } from "@/features/sites/queries";
import { DeleteSiteDialog } from "@/features/sites/DeleteSiteDialog";
import { SiteCard } from "@/features/sites/SiteCard";
import { BulkBar } from "@/features/sites/BulkBar";
import { stillThere } from "@/features/sites/bulk";
import { SiteTable, type TableSort } from "@/features/sites/SiteTable";
import { CONNECTION_MODES, type Site } from "@/lib/api";

const MODE_FILTERS = ["all", ...CONNECTION_MODES] as const;

type SitesView = "table" | "cards";
const VIEW_KEY = "fleetpress.sitesView";

/** The table unless the user chose cards last time. */
function savedView(): SitesView {
  return localStorage.getItem(VIEW_KEY) === "cards" ? "cards" : "table";
}

export function SitesPage() {
  const { t } = useTranslation();
  const sites = useSites();
  const [filter, setFilter] = useState<SiteFilter>(NO_FILTER);
  const [attentionOnly, setAttentionOnly] = useState(false);
  const [view, setView] = useState<SitesView>(savedView);
  const [deleting, setDeleting] = useState<Site | null>(null);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [sort, setSort] = useState<TableSort>({ key: "attention", direction: "asc" });
  const chooseView = (next: SitesView) => {
    localStorage.setItem(VIEW_KEY, next);
    setView(next);
  };

  const all = sites.data ?? [];
  const tags = allTags(all);
  // A tag filter can outlive its tag (the last site with it was edited or deleted).
  const activeTag = filter.tag !== null && tags.includes(filter.tag) ? filter.tag : null;
  const flagged = all.filter(needsAttention).length;
  // Sites that want a look come first.
  const shown = sortSitesBy(filterSites(all, { ...filter, tag: activeTag }), sort.key, sort.direction).filter(
    (site) => !attentionOnly || needsAttention(site),
  );
  // Only ticked sites that are still listed take part in a bulk action.
  const chosen = stillThere(selected, shown);

  return (
    <>
      <PageHeader
        title={t("sites.title")}
        context={all.length > 0 ? t("sites.count", { count: all.length }) : undefined}
        actions={
          <>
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
          </>
        }
      />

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
                className={selectClassName()}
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

            <div role="group" aria-label={t("sites.view.label")} className="ml-auto flex gap-1">
              {(["table", "cards"] as const).map((option) => {
                const Icon = option === "table" ? Rows3 : LayoutGrid;
                return (
                  <Button
                    key={option}
                    size="icon-sm"
                    variant={view === option ? "secondary" : "ghost"}
                    aria-pressed={view === option}
                    aria-label={t(`sites.view.${option}`)}
                    title={t(`sites.view.${option}`)}
                    onClick={() => chooseView(option)}
                  >
                    <Icon aria-hidden="true" />
                  </Button>
                );
              })}
            </div>
          </div>

          {shown.length === 0 ? (
            <EmptyState icon={Search} message={t("sites.noMatches")} />
          ) : view === "table" ? (
            <>
              {chosen.length > 0 ? <BulkBar sites={chosen} onClear={() => setSelected(new Set())} /> : null}
              <SiteTable
                sites={shown}
                sort={sort}
                onSort={setSort}
                onDelete={setDeleting}
                selected={selected}
                onSelect={setSelected}
              />
            </>
          ) : (
            <div className="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-4">
              {shown.map((site) => (
                <SiteCard key={site.id} site={site} onDelete={setDeleting} />
              ))}
            </div>
          )}
        </>
      ) : null}
      {deleting ? (
        <DeleteSiteDialog site={deleting} open onOpenChange={(open) => (open ? null : setDeleting(null))} />
      ) : null}
    </>
  );
}
