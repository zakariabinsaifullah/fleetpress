import { useMutation, useQueryClient } from "@tanstack/react-query";
import { PackageSearch, RefreshCw, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { api, type ExtensionInfo, type Site } from "@/lib/api";
import { formatDateTime } from "@/lib/format";

function Row({ name, detail, children }: { name: string; detail: ReactNode; children: ReactNode }) {
  return (
    <li className="flex items-center justify-between gap-4 px-4 py-3 text-sm">
      <div className="min-w-0">
        <p className="truncate font-medium">{name}</p>
        <p className="text-xs text-muted-foreground">{detail}</p>
      </div>
      <div className="shrink-0 text-right">{children}</div>
    </li>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="mb-2 text-sm font-medium">{title}</h2>
      <ul className="divide-y rounded-xl border">{children}</ul>
    </section>
  );
}

/** A plugin or theme: its version, and whether an update is waiting, blocked, or not needed. */
function ExtensionRow({ item }: { item: ExtensionInfo }) {
  const { t } = useTranslation();
  const detail = (
    <>
      {item.version}
      {item.active ? null : ` · ${t("siteDetail.updates.inactive")}`}
      {item.updateVersion && item.updateBlockedReason ? (
        <span className="mt-0.5 block text-amber-700 dark:text-amber-400">
          {t(`siteDetail.updates.blocked.${item.updateBlockedReason}`, { version: item.updateVersion })}
        </span>
      ) : null}
    </>
  );
  return (
    <Row name={item.name} detail={detail}>
      {item.updateVersion && !item.updateBlockedReason ? (
        <Badge>{t("siteDetail.updates.available", { version: item.updateVersion })}</Badge>
      ) : null}
      {item.updateVersion ? null : (
        <span className="text-xs text-muted-foreground">{t("siteDetail.updates.upToDate")}</span>
      )}
    </Row>
  );
}

/** Extensions with an update first, then by name. */
function sorted(items: ExtensionInfo[]): ExtensionInfo[] {
  return [...items].sort(
    (a, b) => Number(b.updateVersion !== null) - Number(a.updateVersion !== null) || a.name.localeCompare(b.name),
  );
}

/** What is installed on the site and which updates are waiting. Works the same in both modes. */
export function UpdatesTab({ site }: { site: Site }) {
  const { t, i18n } = useTranslation();
  const queryClient = useQueryClient();
  const refresh = useMutation({
    mutationFn: () => api.refreshSiteInventory(site.id),
    onSuccess: (updated) => {
      queryClient.setQueryData(["sites", updated.id], updated);
      void queryClient.invalidateQueries({ queryKey: ["sites"], exact: true });
    },
  });
  const inventory = site.inventory;

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="text-sm text-muted-foreground">
          {site.inventoryCheckedAt
            ? t("siteDetail.updates.checkedAt", { when: formatDateTime(site.inventoryCheckedAt, i18n.language) })
            : null}
        </p>
        <Button variant="outline" disabled={refresh.isPending} onClick={() => refresh.mutate()}>
          <RefreshCw className={refresh.isPending ? "animate-spin" : undefined} aria-hidden="true" />
          {refresh.isPending ? t("siteDetail.updates.checking") : t("siteDetail.updates.check")}
        </Button>
      </div>
      {refresh.error ? <ErrorNote error={refresh.error} /> : null}

      {inventory === null ? <EmptyState icon={PackageSearch} message={t("siteDetail.updates.empty")} /> : null}

      {inventory ? (
        <>
          <p className="text-sm">
            {t("siteDetail.updates.count", { count: site.updatesCount })}{" "}
            <span className="text-muted-foreground">{t("siteDetail.updates.runningNote")}</span>
          </p>
          {inventory.partial ? (
            <p
              role="status"
              className="flex items-start gap-2 rounded-lg border border-amber-500/40 bg-amber-500/5 px-4 py-3 text-sm"
            >
              <TriangleAlert className="mt-0.5 size-4 shrink-0 text-amber-600" aria-hidden="true" />
              {t("siteDetail.updates.partial")}
            </p>
          ) : null}

          <Group title={t("siteDetail.updates.core")}>
            <Row
              name={t("siteDetail.updates.core")}
              detail={
                <>
                  {inventory.core.version}
                  {inventory.core.updateKind
                    ? ` · ${t(inventory.core.updateKind === "major" ? "siteDetail.updates.coreMajor" : "siteDetail.updates.coreMinor")}`
                    : null}
                </>
              }
            >
              {inventory.core.updateVersion ? (
                <Badge>{t("siteDetail.updates.available", { version: inventory.core.updateVersion })}</Badge>
              ) : (
                <span className="text-xs text-muted-foreground">{t("siteDetail.updates.upToDate")}</span>
              )}
            </Row>
          </Group>

          <Group title={t("siteDetail.updates.plugins")}>
            {sorted(inventory.plugins).map((plugin) => (
              <ExtensionRow key={plugin.slug} item={plugin} />
            ))}
          </Group>
          <Group title={t("siteDetail.updates.themes")}>
            {sorted(inventory.themes).map((theme) => (
              <ExtensionRow key={theme.slug} item={theme} />
            ))}
          </Group>

          {inventory.translationUpdates > 0 ? (
            <p className="text-sm text-muted-foreground">
              {t("siteDetail.updates.translations", { count: inventory.translationUpdates })}
            </p>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
