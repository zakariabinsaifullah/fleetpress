import { History, Info, PackageSearch } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { ConfirmDialog } from "@/components/ConfirmDialog";
import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import type { ConnectionMode, Site } from "@/lib/api";
import { formatDateTime } from "@/lib/format";

import { toUpdate, useSiteHistory, useSwitchConnection, useUpdateSite } from "./queries";
import { HealthLabel, ModeBadge, StatusLabel } from "./SiteBadges";

/** A titled group of label/value rows. */
function Facts({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="rounded-xl border p-5">
      <h2 className="mb-3 text-sm font-medium">{title}</h2>
      <dl className="grid grid-cols-[minmax(8rem,auto)_1fr] gap-x-6 gap-y-2 text-sm">{children}</dl>
    </section>
  );
}

function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <>
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="min-w-0 break-words">{children}</dd>
    </>
  );
}

/** Shown wherever something needs a connection the site does not have yet. */
function NotConnectedNote() {
  const { t } = useTranslation();
  return (
    <div className="flex gap-3 rounded-lg border bg-muted/40 px-4 py-3 text-sm">
      <Info className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
      <div>
        <p className="font-medium">{t("siteDetail.connection.pendingTitle")}</p>
        <p className="mt-1 text-muted-foreground">{t("siteDetail.connection.pendingMessage")}</p>
      </div>
    </div>
  );
}

export function OverviewTab({ site }: { site: Site }) {
  const { t, i18n } = useTranslation();
  const unknown = <span className="text-muted-foreground">{t("siteDetail.overview.unknown")}</span>;

  return (
    <div className="flex flex-col gap-4">
      {site.connectionStatus === "pending" ? <NotConnectedNote /> : null}
      <Facts title={t("siteDetail.overview.health")}>
        <Fact label={t("siteDetail.overview.result")}>
          <HealthLabel site={site} />
        </Fact>
        <Fact label={t("siteDetail.overview.lastChecked")}>
          {site.lastCheckedAt ? formatDateTime(site.lastCheckedAt, i18n.language) : t("siteDetail.overview.never")}
        </Fact>
      </Facts>
      <Facts title={t("siteDetail.overview.versions")}>
        <Fact label={t("siteDetail.overview.wordpress")}>{site.wpVersion ?? unknown}</Fact>
        <Fact label={t("siteDetail.overview.php")}>{site.phpVersion ?? unknown}</Fact>
      </Facts>
      <Facts title={t("sites.title")}>
        <Fact label={t("siteDetail.overview.address")}>{site.url}</Fact>
        <Fact label={t("siteDetail.overview.tags")}>
          {site.tags.length > 0 ? (
            <span className="flex flex-wrap gap-1.5">
              {site.tags.map((tag) => (
                <Badge key={tag} variant="secondary">
                  {tag}
                </Badge>
              ))}
            </span>
          ) : (
            <span className="text-muted-foreground">{t("siteDetail.overview.noTags")}</span>
          )}
        </Fact>
        <Fact label={t("siteDetail.overview.added")}>{formatDateTime(site.createdAt, i18n.language)}</Fact>
      </Facts>
    </div>
  );
}

export function UpdatesTab({ site }: { site: Site }) {
  const { t } = useTranslation();
  if (site.connectionStatus === "pending") {
    return <NotConnectedNote />;
  }
  if (site.inventoryCheckedAt === null) {
    return <EmptyState icon={PackageSearch} message={t("siteDetail.updates.empty")} />;
  }
  // The list of plugins and themes arrives with the inventory in Phases 3 and 4.
  return <p className="text-sm">{t("siteDetail.updates.count", { count: site.updatesCount })}</p>;
}

export function HistoryTab({ site }: { site: Site }) {
  const { t, i18n } = useTranslation();
  const history = useSiteHistory(site.id);

  if (history.error) {
    return <ErrorNote error={history.error} />;
  }
  if (history.isPending) {
    return <p className="text-sm text-muted-foreground">{t("common.loading")}</p>;
  }
  if (history.data.length === 0) {
    return <EmptyState icon={History} message={t("siteDetail.history.empty")} />;
  }
  return (
    <ul className="divide-y rounded-xl border">
      {history.data.map((run) => (
        <li key={run.runId} className="flex items-center justify-between gap-4 px-4 py-3 text-sm">
          <span>
            {run.startedAt ? formatDateTime(run.startedAt, i18n.language) : t("siteDetail.history.notStarted")}
          </span>
          <Badge variant="secondary">{t(`siteDetail.runStatus.${run.status}`)}</Badge>
        </li>
      ))}
    </ul>
  );
}

export function ConnectionTab({ site }: { site: Site }) {
  const { t } = useTranslation();
  const switchConnection = useSwitchConnection(site.id);
  const [confirming, setConfirming] = useState(false);
  const other: ConnectionMode = site.connectionMode === "ssh" ? "connector" : "ssh";
  const otherName = t(`sites.mode.${other}`);
  const notSet = <span className="text-muted-foreground">{t("siteDetail.connection.notSet")}</span>;
  const isConnected = site.connectionStatus === "connected";

  return (
    <div className="flex flex-col gap-4">
      {site.connectionStatus === "pending" ? <NotConnectedNote /> : null}
      <Facts title={t("siteDetail.tabs.connection")}>
        <Fact label={t("siteDetail.connection.method")}>
          <ModeBadge mode={site.connectionMode} />
        </Fact>
        <Fact label={t("siteDetail.connection.status")}>
          <StatusLabel status={site.connectionStatus} />
        </Fact>
        {site.connectionMode === "ssh" ? (
          <>
            <Fact label={t("siteDetail.connection.sshHost")}>{site.sshHost ?? notSet}</Fact>
            <Fact label={t("siteDetail.connection.sshUser")}>{site.sshUser ?? notSet}</Fact>
            <Fact label={t("siteDetail.connection.sshPort")}>{site.sshPort}</Fact>
            <Fact label={t("siteDetail.connection.wpPath")}>{site.wpPath ?? notSet}</Fact>
          </>
        ) : null}
      </Facts>

      <div className="flex flex-wrap gap-2">
        {/* Testing needs a connection, which Phases 3 and 4 add. */}
        <Button disabled={!isConnected} title={isConnected ? undefined : t("siteDetail.connection.pendingTitle")}>
          {t("siteDetail.connection.test")}
        </Button>
        <Button
          variant="outline"
          onClick={() => {
            switchConnection.reset();
            setConfirming(true);
          }}
        >
          {t("siteDetail.connection.switch")}
        </Button>
      </div>

      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={t("siteDetail.connection.switchTitle", { mode: otherName })}
        message={t("siteDetail.connection.switchMessage", { mode: otherName })}
        confirmLabel={t("siteDetail.connection.switchConfirm")}
        busy={switchConnection.isPending}
        error={switchConnection.error}
        onConfirm={() => switchConnection.mutate(other, { onSuccess: () => setConfirming(false) })}
      />
    </div>
  );
}

export function NotesTab({ site }: { site: Site }) {
  const { t } = useTranslation();
  const update = useUpdateSite(site.id);
  const [notes, setNotes] = useState(site.notes);
  const unchanged = notes === site.notes;

  return (
    <form
      className="flex max-w-2xl flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        // Show exactly what was stored (the backend trims trailing blank lines).
        update.mutate({ ...toUpdate(site), notes }, { onSuccess: (saved) => setNotes(saved.notes) });
      }}
    >
      <Label htmlFor="site-notes">{t("siteDetail.notes.label")}</Label>
      <Textarea
        id="site-notes"
        rows={8}
        placeholder={t("siteDetail.notes.placeholder")}
        value={notes}
        onChange={(event) => setNotes(event.target.value)}
      />
      {update.error ? <ErrorNote error={update.error} /> : null}
      <div className="flex items-center gap-3">
        <Button type="submit" disabled={unchanged || update.isPending}>
          {t("siteDetail.notes.save")}
        </Button>
        {update.isSuccess && unchanged ? (
          <span role="status" className="text-sm text-muted-foreground">
            {t("common.saved")}
          </span>
        ) : null}
      </div>
    </form>
  );
}
