import { ArrowLeft, Pencil, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useParams } from "react-router";

import { ConfirmDialog } from "@/components/ConfirmDialog";
import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { AttentionNote } from "@/features/runs/AttentionNote";
import { EditSiteDialog } from "@/features/sites/EditSiteDialog";
import { useDeleteSite, useSite } from "@/features/sites/queries";
import { HealthLabel, ModeBadge, StatusLabel } from "@/features/sites/SiteBadges";
import { ConnectionTab, HistoryTab, NotConnectedNote, NotesTab, OverviewTab } from "@/features/sites/SiteDetailTabs";
import { BackupsTab } from "@/features/sites/BackupsTab";
import { UpdatesTab } from "@/features/sites/UpdatesTab";
import type { Site } from "@/lib/api";

const TABS = ["overview", "updates", "backups", "history", "connection", "notes"] as const;

function BackLink() {
  const { t } = useTranslation();
  return (
    <Link
      to="/sites"
      className="mb-4 inline-flex items-center gap-1.5 rounded-sm text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
    >
      <ArrowLeft className="size-4" aria-hidden="true" />
      {t("siteDetail.back")}
    </Link>
  );
}

export function SiteDetailPage() {
  const { t } = useTranslation();
  const { id = "" } = useParams();
  const site = useSite(id);

  return (
    <>
      <BackLink />
      {site.error ? <ErrorNote error={site.error} /> : null}
      {site.isPending ? <p className="text-sm text-muted-foreground">{t("common.loading")}</p> : null}
      {site.data ? <SiteDetail site={site.data} /> : null}
    </>
  );
}

function SiteDetail({ site }: { site: Site }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const remove = useDeleteSite(site.id);
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [alsoRemove, setAlsoRemove] = useState(false);
  // There is something on the server to remove only once an SSH site has been set up.
  const canRemoveFromServer = site.connectionMode === "ssh" && site.wpPath !== null;

  return (
    <>
      <header className="mb-6 flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h1 className="truncate text-2xl font-semibold tracking-tight">{site.name}</h1>
          <p className="mt-1 truncate text-sm text-muted-foreground">{site.url}</p>
          <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1">
            <ModeBadge mode={site.connectionMode} />
            <StatusLabel status={site.connectionStatus} />
            <HealthLabel site={site} />
          </div>
        </div>
        <div className="flex shrink-0 gap-2">
          <Button variant="outline" onClick={() => setEditing(true)}>
            <Pencil aria-hidden="true" />
            {t("siteDetail.edit")}
          </Button>
          <Button
            variant="outline"
            onClick={() => {
              remove.reset();
              setDeleting(true);
            }}
          >
            <Trash2 aria-hidden="true" />
            {t("siteDetail.delete")}
          </Button>
        </div>
      </header>

      <AttentionNote site={site} />
      <Tabs defaultValue="overview">
        <TabsList className="mb-4">
          {TABS.map((tab) => (
            <TabsTrigger key={tab} value={tab}>
              {t(`siteDetail.tabs.${tab}`)}
            </TabsTrigger>
          ))}
        </TabsList>
        <TabsContent value="overview">
          <OverviewTab site={site} />
        </TabsContent>
        <TabsContent value="updates">
          {site.connectionStatus === "pending" ? <NotConnectedNote site={site} /> : <UpdatesTab site={site} />}
        </TabsContent>
        <TabsContent value="backups">
          {site.connectionStatus === "pending" ? <NotConnectedNote site={site} /> : <BackupsTab site={site} />}
        </TabsContent>
        <TabsContent value="history">
          <HistoryTab site={site} />
        </TabsContent>
        <TabsContent value="connection">
          <ConnectionTab site={site} />
        </TabsContent>
        <TabsContent value="notes">
          <NotesTab site={site} />
        </TabsContent>
      </Tabs>

      <EditSiteDialog site={site} open={editing} onOpenChange={setEditing} />
      <ConfirmDialog
        open={deleting}
        onOpenChange={setDeleting}
        title={t("siteDetail.deleteDialog.title", { name: site.name })}
        message={t("siteDetail.deleteDialog.message")}
        confirmLabel={t("siteDetail.deleteDialog.confirm")}
        destructive
        busy={remove.isPending}
        error={remove.error}
        onConfirm={() => remove.mutate(canRemoveFromServer && alsoRemove, { onSuccess: () => void navigate("/sites") })}
      >
        {canRemoveFromServer ? (
          <label className="flex items-start gap-2 text-sm">
            <input
              type="checkbox"
              className="mt-0.5 accent-primary"
              checked={alsoRemove}
              onChange={(event) => setAlsoRemove(event.target.checked)}
            />
            {t("siteDetail.deleteDialog.alsoRemove")}
          </label>
        ) : null}
      </ConfirmDialog>
    </>
  );
}
