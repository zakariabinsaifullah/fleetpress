import { useMutation, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, History, Info } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { ConfirmDialog } from "@/components/ConfirmDialog";
import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { LoadingBlocks } from "@/components/Skeleton";
import { api, type ConnectionMode, type Site } from "@/lib/api";
import { formatDateTime } from "@/lib/format";
import { cn } from "@/lib/utils";

import { toUpdate, useSiteHistory, useSwitchConnection, useUpdateSite } from "./queries";
import { HealthLabel, ModeBadge, StatusLabel } from "./SiteBadges";

/** A titled group of label/value rows. */
function Facts({ title, children, wide = false }: { title: string; children: ReactNode; wide?: boolean }) {
  return (
    <section className={cn("rounded-xl border p-5", wide && "md:col-span-2")}>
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
export function NotConnectedNote({ site }: { site: Site }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap items-center gap-3 rounded-lg border bg-muted/40 px-4 py-3 text-sm">
      <Info className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
      <div className="min-w-0 flex-1">
        <p className="font-medium">{t("siteDetail.connection.pendingTitle")}</p>
        <p className="mt-1 text-muted-foreground">
          {site.connectionMode === "ssh"
            ? t("siteDetail.connection.pendingMessageSsh")
            : t("siteDetail.connection.pendingMessagePlugin")}
        </p>
      </div>
      <Button asChild>
        <Link to={`/sites/${site.id}/connect`}>{t("siteDetail.connection.connect")}</Link>
      </Button>
    </div>
  );
}

export function OverviewTab({ site }: { site: Site }) {
  const { t, i18n } = useTranslation();
  const unknown = <span className="text-muted-foreground">{t("siteDetail.overview.unknown")}</span>;

  return (
    <div className="grid gap-4 md:grid-cols-2">
      {site.connectionStatus === "pending" ? (
        <div className="md:col-span-2">
          <NotConnectedNote site={site} />
        </div>
      ) : null}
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
      <Facts title={t("sites.title")} wide>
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

export function HistoryTab({ site }: { site: Site }) {
  const { t, i18n } = useTranslation();
  const history = useSiteHistory(site.id);

  if (history.error) {
    return <ErrorNote error={history.error} />;
  }
  if (history.isPending) {
    return <LoadingBlocks count={3} />;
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
  const queryClient = useQueryClient();
  const switchConnection = useSwitchConnection(site.id);
  const [confirming, setConfirming] = useState<"switch" | "remove" | null>(null);
  const other: ConnectionMode = site.connectionMode === "ssh" ? "connector" : "ssh";
  const otherName = t(`sites.mode.${other}`);
  const notSet = <span className="text-muted-foreground">{t("siteDetail.connection.notSet")}</span>;
  const isSsh = site.connectionMode === "ssh";
  // "Set up" means the connect steps were finished at least once, whatever the last test said.
  const isSetUp = isSsh ? site.wpPath !== null : site.connectorKeyId !== null;

  /** Reloads the site after something on the backend changed it. */
  const reload = () => {
    void queryClient.invalidateQueries({ queryKey: ["sites"] });
  };
  const test = useMutation({ mutationFn: () => api.testSiteConnection(site.id), onSettled: reload });
  // SSH: remove FleetPress's folder and key from the server. Plugin: tell the site to forget this app.
  const remove = useMutation({
    mutationFn: () => (isSsh ? api.sshRemoveFromServer(site.id) : api.connectorUnpair(site.id)),
    onSuccess: () => {
      reload();
      setConfirming(null);
    },
  });

  return (
    <div className="flex flex-col gap-4">
      {site.connectionStatus === "pending" ? <NotConnectedNote site={site} /> : null}
      <Facts title={t("siteDetail.tabs.connection")}>
        <Fact label={t("siteDetail.connection.method")}>
          <ModeBadge mode={site.connectionMode} />
        </Fact>
        <Fact label={t("siteDetail.connection.status")}>
          <StatusLabel status={site.connectionStatus} />
        </Fact>
        {isSsh ? (
          <>
            <Fact label={t("siteDetail.connection.sshHost")}>{site.sshHost ?? notSet}</Fact>
            <Fact label={t("siteDetail.connection.sshUser")}>{site.sshUser ?? notSet}</Fact>
            <Fact label={t("siteDetail.connection.sshPort")}>{site.sshPort}</Fact>
            <Fact label={t("siteDetail.connection.wpPath")}>{site.wpPath ?? notSet}</Fact>
          </>
        ) : (
          <>
            <Fact label={t("siteDetail.connection.connectorVersion")}>{site.connectorVersion ?? notSet}</Fact>
            {/* What the site reported at its last test; meaningless once the app is disconnected. */}
            {isSetUp && site.capabilities ? (
              <Fact label={t("siteDetail.connection.rescue")}>
                {site.capabilities.rescue
                  ? t("siteDetail.connection.rescueReady")
                  : t("siteDetail.connection.rescueMissing")}
              </Fact>
            ) : null}
          </>
        )}
      </Facts>

      {test.data ? (
        <p role="status" className="flex items-start gap-2 text-sm">
          <CircleCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
          {t("siteDetail.connection.testOk", { wp: test.data.wpVersion, php: test.data.phpVersion })}
        </p>
      ) : null}
      {test.error ? <ErrorNote error={test.error} /> : null}

      <div className="flex flex-wrap gap-2">
        <Button
          disabled={!isSetUp || test.isPending}
          title={isSetUp ? undefined : t("siteDetail.connection.pendingTitle")}
          onClick={() => test.mutate()}
        >
          {test.isPending ? t("siteDetail.connection.testing") : t("siteDetail.connection.test")}
        </Button>
        {isSetUp ? (
          <Button variant="outline" asChild>
            <Link to={`/sites/${site.id}/connect`}>{t("siteDetail.connection.reconnect")}</Link>
          </Button>
        ) : null}
        <Button
          variant="outline"
          onClick={() => {
            switchConnection.reset();
            setConfirming("switch");
          }}
        >
          {t("siteDetail.connection.switch")}
        </Button>
        {isSetUp ? (
          <Button
            variant="outline"
            onClick={() => {
              remove.reset();
              setConfirming("remove");
            }}
          >
            {isSsh ? t("siteDetail.connection.remove") : t("siteDetail.connection.disconnect")}
          </Button>
        ) : null}
      </div>

      <ConfirmDialog
        open={confirming === "switch"}
        onOpenChange={(open) => setConfirming(open ? "switch" : null)}
        title={t("siteDetail.connection.switchTitle", { mode: otherName })}
        message={t("siteDetail.connection.switchMessage", { mode: otherName })}
        confirmLabel={t("siteDetail.connection.switchConfirm")}
        busy={switchConnection.isPending}
        error={switchConnection.error}
        onConfirm={() => switchConnection.mutate(other, { onSuccess: () => setConfirming(null) })}
      />
      <ConfirmDialog
        open={confirming === "remove"}
        onOpenChange={(open) => setConfirming(open ? "remove" : null)}
        title={isSsh ? t("siteDetail.connection.removeTitle") : t("siteDetail.connection.disconnectTitle")}
        message={isSsh ? t("siteDetail.connection.removeMessage") : t("siteDetail.connection.disconnectMessage")}
        confirmLabel={isSsh ? t("siteDetail.connection.removeConfirm") : t("siteDetail.connection.disconnectConfirm")}
        destructive
        busy={remove.isPending}
        error={remove.error}
        onConfirm={() => remove.mutate()}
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
