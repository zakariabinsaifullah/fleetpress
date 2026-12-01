import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Archive, Ban, HeartPulse, PackageCheck, PlugZap, ShieldCheck } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { ActionGrid, ActionRow } from "@/components/ActionGrid";
import { ErrorNote } from "@/components/ErrorNote";
import { Mono } from "@/components/Mono";
import { Panel } from "@/components/Panel";
import { Stat, StatStrip } from "@/components/StatStrip";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import type { InstallPreset } from "@/features/runs/RunSetup";
import { useActiveRun, useStartRun } from "@/features/runs/queries";
import { FIRST_OPTIONS } from "@/features/runs/selection";
import { useSettings } from "@/features/settings/useSettings";
import { api, type Site } from "@/lib/api";
import { displayUrl, formatDateTime, formatRelative } from "@/lib/format";

import { ConnectorUpdateNote } from "./ConnectorUpdateNote";
import { siteState, stateTone } from "./filter";
import { NotConnectedNote } from "./SiteDetailTabs";

const STATE_DOT = {
  danger: "bg-danger",
  warning: "bg-warning",
  success: "bg-success",
  neutral: "bg-muted-foreground/40",
} as const;

const STATE_TONE = { danger: "danger", warning: "warning", success: "success", neutral: "muted" } as const;

export type SiteTab = "overview" | "updates" | "backups" | "ai" | "history" | "connection" | "notes";

/** What a site's waiting updates are made of, from its last inventory. */
function waiting(site: Site) {
  const inventory = site.inventory;
  const ready = (items: { updateVersion: string | null; updateBlockedReason: unknown }[]) =>
    items.filter((item) => item.updateVersion !== null && item.updateBlockedReason === null).length;
  return {
    plugins: inventory ? ready(inventory.plugins) : 0,
    themes: inventory ? ready(inventory.themes) : 0,
    core: inventory?.core.updateVersion ?? null,
  };
}

/** The site at a glance: a strip of figures, quick actions, and the details. */
export function OverviewTab({ site, onOpenTab }: { site: Site; onOpenTab: (tab: SiteTab) => void }) {
  const { t, i18n } = useTranslation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const settings = useSettings();
  const active = useActiveRun();
  const start = useStartRun();
  const reload = () => void queryClient.invalidateQueries({ queryKey: ["sites"] });
  const test = useMutation({ mutationFn: () => api.testSiteConnection(site.id), onSettled: reload });
  const refresh = useMutation({ mutationFn: () => api.refreshSiteInventory(site.id), onSettled: reload });
  const markTest = useMutation({ mutationFn: (test: boolean) => api.setSiteTest(site.id, test), onSettled: reload });

  const state = siteState(site);
  const tone = stateTone(state);
  const pending = site.connectionStatus === "pending";
  const updates = waiting(site);
  const unknown = t("siteDetail.overview.unknown");
  const checked = site.lastCheckedAt
    ? formatRelative(site.lastCheckedAt, i18n.language)
    : t("siteDetail.overview.never");
  const endpoint =
    site.connectionMode === "ssh"
      ? site.sshHost
        ? `${site.sshUser ?? "?"}@${site.sshHost}:${site.sshPort}`
        : t("siteDetail.connection.notSet")
      : site.connectorVersion
        ? t("siteDetail.quick.connectorVersion", { version: site.connectorVersion })
        : t("siteDetail.connection.notSet");
  const busyRun = start.isPending || Boolean(active.data);

  return (
    <div className="flex flex-col gap-4">
      {pending ? <NotConnectedNote site={site} /> : null}
      <ConnectorUpdateNote site={site} />

      <StatStrip>
        <Stat
          label={t("siteDetail.overview.health")}
          dot={STATE_DOT[tone]}
          value={<span className="font-sans text-xl">{t(`sites.state.${state}`)}</span>}
          caption={t("siteDetail.quick.checked", { when: checked })}
        />
        <Stat
          label={t("siteDetail.quick.updates")}
          value={site.inventory ? site.updatesCount : "–"}
          caption={
            site.inventory
              ? t("siteDetail.quick.updatesCaption", { plugins: updates.plugins, themes: updates.themes })
              : t("siteDetail.quick.notListed")
          }
        />
        <Stat
          label={t("siteDetail.overview.wordpress")}
          value={site.wpVersion ?? "–"}
          caption={
            updates.core
              ? t("siteDetail.quick.coreUpdate", { version: updates.core })
              : t("siteDetail.quick.coreCurrent")
          }
        />
        <Stat
          label={t("siteDetail.overview.php")}
          value={site.phpVersion ?? "–"}
          caption={site.phpVersion ? null : unknown}
        />
      </StatStrip>

      <Panel title={t("siteDetail.quick.title")} flush>
        <ActionGrid>
          <ActionRow
            icon={PlugZap}
            label={t(`sites.mode.${site.connectionMode}`)}
            value={<Mono>{endpoint}</Mono>}
            caption={t(`sites.status.${site.connectionStatus}`)}
            tone={site.connectionStatus === "error" ? "danger" : "default"}
            action={
              <Button
                size="sm"
                variant="outline"
                disabled={pending || test.isPending || site.lockedByRunId !== null}
                onClick={() => test.mutate()}
              >
                {test.isPending ? t("siteDetail.connection.testing") : t("siteDetail.quick.test")}
              </Button>
            }
          />
          <ActionRow
            icon={HeartPulse}
            label={t("siteDetail.overview.health")}
            value={t(`sites.state.${state}`)}
            caption={t("siteDetail.quick.checked", { when: checked })}
            tone={STATE_TONE[tone]}
            action={
              <Button
                size="sm"
                variant="outline"
                disabled={pending || busyRun}
                title={active.data ? t("runs.new.active") : undefined}
                onClick={() =>
                  start.mutate(
                    { siteIds: [site.id], options: FIRST_OPTIONS },
                    { onSuccess: (run) => void navigate(`/runs/${run.id}`) },
                  )
                }
              >
                {t("siteDetail.quick.checkNow")}
              </Button>
            }
          />
          <ActionRow
            icon={PackageCheck}
            label={t("siteDetail.quick.updates")}
            value={
              site.inventory
                ? site.updatesCount > 0
                  ? t("sites.updates", { count: site.updatesCount })
                  : t("siteDetail.updates.upToDate")
                : t("siteDetail.quick.notListed")
            }
            caption={
              site.inventoryCheckedAt
                ? t("siteDetail.quick.listed", { when: formatRelative(site.inventoryCheckedAt, i18n.language) })
                : null
            }
            tone={site.updatesCount > 0 ? "warning" : "default"}
            action={
              site.updatesCount > 0 ? (
                <Button size="sm" variant="outline" asChild>
                  <Link to="/runs" state={{ install: true, siteIds: [site.id] } satisfies InstallPreset}>
                    {t("siteDetail.quick.install")}
                  </Link>
                </Button>
              ) : (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={pending || refresh.isPending}
                  onClick={() => refresh.mutate()}
                >
                  {refresh.isPending ? t("siteDetail.updates.checking") : t("siteDetail.quick.lookForUpdates")}
                </Button>
              )
            }
          />
          <ActionRow
            icon={Ban}
            label={t("siteDetail.updates.neverUpdate")}
            value={t("siteDetail.quick.neverCount", { count: site.excludedSlugs.length })}
            caption={t("siteDetail.quick.neverCaption")}
            tone={site.excludedSlugs.length > 0 ? "default" : "muted"}
            action={
              <Button size="sm" variant="outline" disabled={pending} onClick={() => onOpenTab("updates")}>
                {t("siteDetail.quick.manage")}
              </Button>
            }
          />
          <ActionRow
            icon={Archive}
            label={t("siteDetail.tabs.backups")}
            value={
              settings.data?.backupBeforeUpdates === false
                ? t("siteDetail.quick.backupsSkipped")
                : t("siteDetail.quick.backupsOn")
            }
            caption={t("siteDetail.quick.backupsKept", { count: settings.data?.backupRetention ?? 5 })}
            tone={settings.data?.backupBeforeUpdates === false ? "warning" : "default"}
            action={
              <Button size="sm" variant="outline" disabled={pending} onClick={() => onOpenTab("backups")}>
                {t("siteDetail.quick.open")}
              </Button>
            }
          />
          <ActionRow
            icon={ShieldCheck}
            label={t("settings.corePolicy.label")}
            value={settings.data ? t(`settings.corePolicy.${settings.data.coreUpdatePolicy}`) : unknown}
            caption={t("siteDetail.quick.allSites")}
            action={
              <Button size="sm" variant="outline" asChild>
                <Link to="/settings">{t("settings.title")}</Link>
              </Button>
            }
          />
        </ActionGrid>
      </Panel>
      {test.data ? (
        <p role="status" className="text-sm text-success-text">
          {t("siteDetail.connection.testOk", { wp: test.data.wpVersion, php: test.data.phpVersion })}
        </p>
      ) : null}
      {test.error ? <ErrorNote error={test.error} /> : null}
      {refresh.error ? <ErrorNote error={refresh.error} /> : null}
      {start.error ? <ErrorNote error={start.error} /> : null}

      <Panel title={t("siteDetail.quick.details")}>
        <label className="mb-3 flex items-start gap-3 text-sm">
          <input
            type="checkbox"
            className="mt-0.5 size-4 accent-primary"
            checked={site.isTestSite}
            disabled={markTest.isPending}
            onChange={(event) => markTest.mutate(event.target.checked)}
          />
          <span>
            <span className="font-medium">{t("siteDetail.testSite.label")}</span>
            <span className="block text-muted-foreground">{t("siteDetail.testSite.hint")}</span>
          </span>
        </label>
        <dl className="grid grid-cols-[minmax(8rem,auto)_1fr] gap-x-6 gap-y-2.5 text-sm">
          <dt className="text-muted-foreground">{t("siteDetail.overview.address")}</dt>
          <dd className="min-w-0 break-words">
            <Mono>{displayUrl(site.url)}</Mono>
          </dd>
          {site.connectionMode === "ssh" && site.wpPath ? (
            <>
              <dt className="text-muted-foreground">{t("siteDetail.connection.wpPath")}</dt>
              <dd className="min-w-0 break-words">
                <Mono>{site.wpPath}</Mono>
              </dd>
            </>
          ) : null}
          <dt className="text-muted-foreground">{t("siteDetail.overview.tags")}</dt>
          <dd>
            {site.tags.length > 0 ? (
              <span className="flex flex-wrap gap-1.5">
                {site.tags.map((tag) => (
                  <Badge key={tag} variant="outline" className="font-normal">
                    {tag}
                  </Badge>
                ))}
              </span>
            ) : (
              <span className="text-muted-foreground">{t("siteDetail.overview.noTags")}</span>
            )}
          </dd>
          <dt className="text-muted-foreground">{t("siteDetail.overview.added")}</dt>
          <dd>{formatDateTime(site.createdAt, i18n.language)}</dd>
          {site.notes.trim() ? (
            <>
              <dt className="text-muted-foreground">{t("siteDetail.tabs.notes")}</dt>
              <dd className="line-clamp-2 min-w-0 break-words whitespace-pre-line">{site.notes}</dd>
            </>
          ) : null}
        </dl>
      </Panel>
    </div>
  );
}
