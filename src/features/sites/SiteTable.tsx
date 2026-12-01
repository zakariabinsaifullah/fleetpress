import { ArrowDown, ArrowUp, ArrowUpDown, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import type { Site } from "@/lib/api";
import { displayUrl, formatDateTime, formatRelative } from "@/lib/format";
import { cn } from "@/lib/utils";

import { type SortDirection, type SortKey } from "./filter";
import { ModeBadge, StateMarker, StatusPill } from "./SiteBadges";

export interface TableSort {
  key: SortKey;
  direction: SortDirection;
}

/** The columns, in order, and the sort key each one uses. */
const COLUMNS: { id: string; sort: SortKey | null; className?: string }[] = [
  { id: "site", sort: "name" },
  { id: "status", sort: "status" },
  { id: "connection", sort: "mode" },
  { id: "wordpress", sort: "wordpress" },
  { id: "updates", sort: "updates", className: "text-right" },
  { id: "checked", sort: "checked" },
];

interface SiteTableProps {
  sites: Site[];
  sort: TableSort;
  onSort: (sort: TableSort) => void;
  /** Asks to delete a site (the page shows the confirmation). */
  onDelete: (site: Site) => void;
  /** Ticked sites, for bulk actions. */
  selected: ReadonlySet<string>;
  onSelect: (selected: ReadonlySet<string>) => void;
}

/** Every site in one row each. Click a column title to sort; click a row to open the site. */
export function SiteTable({ sites, sort, onSort, onDelete, selected, onSelect }: SiteTableProps) {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();

  const toggle = (key: SortKey) => {
    if (sort.key !== key) {
      // Numbers and dates read best newest or biggest first.
      const firstDirection: SortDirection = key === "updates" || key === "checked" ? "desc" : "asc";
      onSort({ key, direction: firstDirection });
    } else if (sort.direction === "asc") {
      onSort({ key, direction: "desc" });
    } else {
      onSort({ key: "attention", direction: "asc" });
    }
  };

  const allTicked = sites.length > 0 && sites.every((site) => selected.has(site.id));
  const tick = (id: string, on: boolean) => {
    const next = new Set(selected);
    if (on) {
      next.add(id);
    } else {
      next.delete(id);
    }
    onSelect(next);
  };

  return (
    <div className="overflow-x-auto rounded-xl border">
      <table className="w-full text-sm">
        <thead className="bg-muted/40 text-left text-xs text-muted-foreground">
          <tr>
            <th scope="col" className="w-10 py-2.5 pl-4">
              <input
                type="checkbox"
                className="size-4 accent-primary"
                aria-label={t("sites.bulk.selectAll")}
                checked={allTicked}
                onChange={(event) => onSelect(event.target.checked ? new Set(sites.map((site) => site.id)) : new Set())}
              />
            </th>
            {COLUMNS.map((column) => {
              const active = column.sort !== null && sort.key === column.sort;
              const ariaSort = active ? (sort.direction === "asc" ? "ascending" : "descending") : undefined;
              const Icon = active ? (sort.direction === "asc" ? ArrowUp : ArrowDown) : ArrowUpDown;
              return (
                <th
                  key={column.id}
                  scope="col"
                  aria-sort={ariaSort}
                  className={cn("px-4 py-2.5 font-medium", column.className)}
                >
                  {column.sort === null ? (
                    t(`sites.table.${column.id}`)
                  ) : (
                    <button
                      type="button"
                      className={cn(
                        "inline-flex items-center gap-1 rounded-sm outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50",
                        active && "text-foreground",
                      )}
                      onClick={() => column.sort && toggle(column.sort)}
                    >
                      {t(`sites.table.${column.id}`)}
                      <Icon className={cn("size-3.5", !active && "opacity-40")} aria-hidden="true" />
                    </button>
                  )}
                </th>
              );
            })}
            <th scope="col" className="w-12 px-2 py-2.5">
              <span className="sr-only">{t("sites.table.actions")}</span>
            </th>
          </tr>
        </thead>
        <tbody className="divide-y">
          {sites.map((site) => (
            <tr
              key={site.id}
              className="cursor-pointer transition-colors hover:bg-accent/40"
              onClick={() => void navigate(`/sites/${site.id}`)}
            >
              <td className="py-3 pl-4" onClick={(event) => event.stopPropagation()}>
                <input
                  type="checkbox"
                  className="size-4 accent-primary"
                  aria-label={t("sites.bulk.select", { name: site.name })}
                  checked={selected.has(site.id)}
                  onChange={(event) => tick(site.id, event.target.checked)}
                />
              </td>
              <td className="relative px-4 py-3">
                <StateMarker site={site} className="top-1/2 h-9 -translate-y-1/2" />
                {/* The link makes the row reachable by keyboard; the row click is for the mouse. */}
                <Link
                  to={`/sites/${site.id}`}
                  className="block min-w-0 rounded-sm font-medium outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
                  onClick={(event) => event.stopPropagation()}
                >
                  <span className="block truncate">{site.name}</span>
                </Link>
                <span className="block truncate font-mono text-xs text-muted-foreground">{displayUrl(site.url)}</span>
                {site.tags.length > 0 ? (
                  <ul className="mt-1.5 flex flex-wrap gap-1">
                    {site.tags.map((tag) => (
                      <li key={tag}>
                        <Badge variant="outline" className="h-4 px-1.5 text-[0.7rem] font-normal">
                          {tag}
                        </Badge>
                      </li>
                    ))}
                  </ul>
                ) : null}
              </td>
              <td className="px-4 py-3">
                <StatusPill site={site} />
              </td>
              <td className="px-4 py-3">
                <ModeBadge mode={site.connectionMode} />
              </td>
              <td className="px-4 py-3 font-mono text-[0.85rem] tabular-nums">
                {site.wpVersion ?? <span className="text-muted-foreground">{t("sites.table.unknown")}</span>}
              </td>
              <td className="px-4 py-3 text-right">
                {site.updatesCount > 0 ? (
                  <Badge variant="secondary" className="font-mono tabular-nums">
                    {site.updatesCount}
                  </Badge>
                ) : (
                  <span className="text-muted-foreground">{t("sites.table.none")}</span>
                )}
              </td>
              <td className="px-4 py-3 whitespace-nowrap text-muted-foreground">
                {site.lastCheckedAt ? (
                  <time dateTime={site.lastCheckedAt} title={formatDateTime(site.lastCheckedAt, i18n.language)}>
                    {formatRelative(site.lastCheckedAt, i18n.language)}
                  </time>
                ) : (
                  t("sites.table.never")
                )}
              </td>
              <td className="px-2 py-3 text-right">
                <Button
                  size="icon-sm"
                  variant="ghost"
                  className="text-muted-foreground hover:text-destructive"
                  aria-label={t("sites.deleteSite", { name: site.name })}
                  title={
                    site.lockedByRunId !== null
                      ? t("errors.site_busy.message")
                      : t("sites.deleteSite", { name: site.name })
                  }
                  disabled={site.lockedByRunId !== null}
                  onClick={(event) => {
                    // Not a click on the row: that would open the site.
                    event.stopPropagation();
                    onDelete(site);
                  }}
                >
                  <Trash2 aria-hidden="true" />
                </Button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
