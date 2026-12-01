import { useMutation, useQueryClient } from "@tanstack/react-query";
import { PackageSearch, RefreshCw, TriangleAlert } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { api, type ExtensionInfo, type Site } from "@/lib/api";
import { formatDateTime } from "@/lib/format";

import { toUpdate, useUpdateSite } from "./queries";
import { WhatsNew } from "./WhatsNew";

function Row({
  name,
  detail,
  children,
  below,
}: {
  name: string;
  detail: ReactNode;
  children: ReactNode;
  below?: ReactNode;
}) {
  return (
    <li className="flex flex-col gap-2 px-4 py-3 text-sm">
      <div className="flex items-center justify-between gap-4">
        <div className="min-w-0">
          <p className="truncate font-medium">{name}</p>
          <p className="text-xs text-muted-foreground">{detail}</p>
        </div>
        <div className="shrink-0 text-right">{children}</div>
      </div>
      {below}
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

interface ExtensionRowProps {
  item: ExtensionInfo;
  /** On this site's "never update" list. */
  excluded: boolean;
  busy: boolean;
  onExclude: (excluded: boolean) => void;
  /** Offer "What's new" (plugins: WordPress.org has their changelogs). */
  changelog?: boolean;
}

/** A plugin or theme: its version, whether an update is waiting, and the "never update" switch. */
function ExtensionRow({ item, excluded, busy, onExclude, changelog = false }: ExtensionRowProps) {
  const { t } = useTranslation();
  const [showChanges, setShowChanges] = useState(false);
  const detail = (
    <>
      {item.version}
      {item.active ? null : ` · ${t("siteDetail.updates.inactive")}`}
      {excluded ? ` · ${t("siteDetail.updates.neverUpdateOn")}` : null}
      {item.updateVersion && item.updateBlockedReason ? (
        <span className="mt-0.5 block text-warning-text">
          {t(`siteDetail.updates.blocked.${item.updateBlockedReason}`, { version: item.updateVersion })}
        </span>
      ) : null}
    </>
  );
  return (
    <Row
      name={item.name}
      detail={detail}
      below={
        showChanges && item.updateVersion ? (
          <WhatsNew slug={item.slug} from={item.version} to={item.updateVersion} />
        ) : null
      }
    >
      <div className="flex items-center justify-end gap-3">
        {changelog && item.updateVersion ? (
          <Button size="xs" variant="ghost" aria-expanded={showChanges} onClick={() => setShowChanges(!showChanges)}>
            {t("siteDetail.updates.whatsNew")}
          </Button>
        ) : null}
        {item.updateVersion && !item.updateBlockedReason ? (
          <Badge variant={excluded ? "outline" : "default"}>
            {t("siteDetail.updates.available", { version: item.updateVersion })}
          </Badge>
        ) : null}
        {item.updateVersion ? null : (
          <span className="text-xs text-muted-foreground">{t("siteDetail.updates.upToDate")}</span>
        )}
        <Button
          size="xs"
          variant={excluded ? "default" : "outline"}
          aria-pressed={excluded}
          title={t("siteDetail.updates.neverUpdateHint")}
          disabled={busy}
          onClick={() => onExclude(!excluded)}
        >
          {t("siteDetail.updates.neverUpdate")}
        </Button>
      </div>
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
  const save = useUpdateSite(site.id);
  /** Adds or removes a plugin or theme from this site's "never update" list. */
  const exclude = (slug: string, excluded: boolean) => {
    const others = site.excludedSlugs.filter((existing) => existing !== slug);
    save.mutate({ ...toUpdate(site), excludedSlugs: excluded ? [...others, slug] : others });
  };
  const row = (item: ExtensionInfo, changelog = false) => (
    <ExtensionRow
      key={item.slug}
      item={item}
      excluded={site.excludedSlugs.includes(item.slug)}
      busy={save.isPending}
      onExclude={(excluded) => exclude(item.slug, excluded)}
      changelog={changelog}
    />
  );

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
      {save.error ? <ErrorNote error={save.error} /> : null}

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
              className="flex items-start gap-2 rounded-lg border border-warning/50 bg-warning-muted px-4 py-3 text-sm"
            >
              <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden="true" />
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
            {sorted(inventory.plugins).map((item) => row(item, true))}
          </Group>
          <Group title={t("siteDetail.updates.themes")}>{sorted(inventory.themes).map((item) => row(item))}</Group>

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
