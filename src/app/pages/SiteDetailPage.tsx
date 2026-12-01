import { ArrowLeft, Download, Pencil, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useParams } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { Mono } from "@/components/Mono";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { LoadingBlocks } from "@/components/Skeleton";
import { AttentionNote } from "@/features/runs/AttentionNote";
import { DeleteSiteDialog } from "@/features/sites/DeleteSiteDialog";
import { EditSiteDialog } from "@/features/sites/EditSiteDialog";
import { useSite } from "@/features/sites/queries";
import { ModeBadge, StatusPill } from "@/features/sites/SiteBadges";
import { AiTab } from "@/features/ai/AiTab";
import type { InstallPreset } from "@/features/runs/RunSetup";
import { OverviewTab, type SiteTab } from "@/features/sites/OverviewTab";
import { ConnectionTab, HistoryTab, NotConnectedNote, NotesTab } from "@/features/sites/SiteDetailTabs";
import { BackupsTab } from "@/features/sites/BackupsTab";
import { UpdatesTab } from "@/features/sites/UpdatesTab";
import type { Site } from "@/lib/api";
import { displayUrl } from "@/lib/format";

const TABS: readonly SiteTab[] = ["overview", "updates", "backups", "ai", "history", "connection", "notes"];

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
  const { id = "" } = useParams();
  const site = useSite(id);

  return (
    <>
      <BackLink />
      {site.error ? <ErrorNote error={site.error} /> : null}
      {site.isPending ? <LoadingBlocks count={3} /> : null}
      {site.data ? <SiteDetail site={site.data} /> : null}
    </>
  );
}

function SiteDetail({ site }: { site: Site }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [tab, setTab] = useState<SiteTab>("overview");

  return (
    <>
      <PageHeader
        title={site.name}
        context={
          <span className="flex flex-wrap items-center gap-2.5">
            <Mono>{displayUrl(site.url)}</Mono>
            <ModeBadge mode={site.connectionMode} />
            <StatusPill site={site} />
          </span>
        }
        actions={
          <>
            {site.updatesCount > 0 && site.connectionStatus !== "pending" ? (
              <Button size="sm" asChild>
                <Link to="/runs" state={{ install: true, siteIds: [site.id] } satisfies InstallPreset}>
                  <Download aria-hidden="true" />
                  {t("siteDetail.updateThis")}
                </Link>
              </Button>
            ) : null}
            <Button size="sm" variant="outline" onClick={() => setEditing(true)}>
              <Pencil aria-hidden="true" />
              {t("siteDetail.edit")}
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={site.lockedByRunId !== null}
              title={site.lockedByRunId !== null ? t("errors.site_busy.message") : undefined}
              onClick={() => setDeleting(true)}
            >
              <Trash2 aria-hidden="true" />
              {t("siteDetail.delete")}
            </Button>
          </>
        }
      />

      <AttentionNote site={site} />
      <Tabs value={tab} onValueChange={(value) => setTab(TABS.find((name) => name === value) ?? "overview")}>
        <TabsList variant="line" className="mb-5 w-full justify-start gap-4 border-b px-0">
          {TABS.map((tab) => (
            <TabsTrigger key={tab} value={tab}>
              {t(`siteDetail.tabs.${tab}`)}
            </TabsTrigger>
          ))}
        </TabsList>
        <TabsContent value="overview">
          <OverviewTab site={site} onOpenTab={setTab} />
        </TabsContent>
        <TabsContent value="updates">
          {site.connectionStatus === "pending" ? <NotConnectedNote site={site} /> : <UpdatesTab site={site} />}
        </TabsContent>
        <TabsContent value="backups">
          {site.connectionStatus === "pending" ? <NotConnectedNote site={site} /> : <BackupsTab site={site} />}
        </TabsContent>
        <TabsContent value="ai">
          {site.connectionStatus === "pending" ? <NotConnectedNote site={site} /> : <AiTab site={site} />}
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
      <DeleteSiteDialog
        site={site}
        open={deleting}
        onOpenChange={setDeleting}
        onDeleted={() => void navigate("/sites")}
      />
    </>
  );
}
