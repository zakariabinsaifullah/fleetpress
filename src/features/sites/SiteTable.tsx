import { ArrowDown, ArrowUp, ArrowUpDown } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { Badge } from "@/components/ui/badge";
import type { Site } from "@/lib/api";
import { displayUrl, formatDateTime, formatRelative } from "@/lib/format";
import { cn } from "@/lib/utils";

import { siteState, type SortDirection, type SortKey, stateTone } from "./filter";
import { ModeBadge, StatusPill } from "./SiteBadges";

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

/** A thin coloured edge on the first cell, so a site in trouble stands out. */
const EDGE = {
  danger: "border-l-danger",
  warning: "border-l-warning",
  success: "border-l-transparent",
  neutral: "border-l-transparent",
} as const;

interface SiteTableProps {
  sites: Site[];
  sort: TableSort;
  onSort: (sort: TableSort) => void;
}

/** Every site in one row each. Click a column title to sort; click a row to open the site. */
export function SiteTable({ sites, sort, onSort }: SiteTableProps) {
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

  return (
    <div className="overflow-x-auto rounded-xl border">
      <table className="w-full text-sm">
        <thead className="bg-muted/40 text-left text-xs text-muted-foreground">
          <tr>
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
          </tr>
        </thead>
        <tbody className="divide-y">
          {sites.map((site) => (
            <tr
              key={site.id}
              className="cursor-pointer transition-colors hover:bg-accent/40"
              onClick={() => void navigate(`/sites/${site.id}`)}
            >
              <td className={cn("border-l-4 px-4 py-3", EDGE[stateTone(siteState(site))])}>
                {/* The link makes the row reachable by keyboard; the row click is for the mouse. */}
                <Link
                  to={`/sites/${site.id}`}
                  className="block min-w-0 rounded-sm font-medium outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
                  onClick={(event) => event.stopPropagation()}
                >
                  <span className="block truncate">{site.name}</span>
                </Link>
                <span className="block truncate text-xs text-muted-foreground">{displayUrl(site.url)}</span>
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
              <td className="px-4 py-3 tabular-nums">
                {site.wpVersion ?? <span className="text-muted-foreground">{t("sites.table.unknown")}</span>}
              </td>
              <td className="px-4 py-3 text-right">
                {site.updatesCount > 0 ? (
                  <Badge variant="secondary" className="tabular-nums">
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
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
