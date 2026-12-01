import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive, CircleCheck, RefreshCw, TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ConfirmDialog } from "@/components/ConfirmDialog";
import { EmptyState } from "@/components/EmptyState";
import { ErrorNote } from "@/components/ErrorNote";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { LoadingBlocks } from "@/components/Skeleton";
import { useActiveRun } from "@/features/runs/queries";
import { useSettings } from "@/features/settings/useSettings";
import { api, type Backup, type Site } from "@/lib/api";
import { formatDateTime, formatSize } from "@/lib/format";

import { OffsiteCopies, offsiteKey } from "./OffsiteCopies";

type Pending = { action: "restore" | "delete"; backup: Backup } | { action: "clean" } | null;

/** A site's backups: what FleetPress recorded, checked against the site. Works the same in both modes. */
export function BackupsTab({ site }: { site: Site }) {
  const { t, i18n } = useTranslation();
  const queryClient = useQueryClient();
  const settings = useSettings();
  const active = useActiveRun();
  const key = ["sites", site.id, "backups"];
  const list = useQuery({ queryKey: key, queryFn: () => api.listSiteBackups(site.id) });
  const [pending, setPending] = useState<Pending>(null);
  const [outcome, setOutcome] = useState<string | null>(null);
  const reload = () => {
    void queryClient.invalidateQueries({ queryKey: key });
    void queryClient.invalidateQueries({ queryKey: ["sites"] });
  };

  const act = useMutation({
    mutationFn: async (todo: NonNullable<Pending>) => {
      if (todo.action === "clean") {
        const removed = await api.cleanSiteBackups(site.id);
        return t("backups.cleaned", { count: removed });
      }
      if (todo.action === "delete") {
        await api.deleteSiteBackup(site.id, todo.backup.id);
        return t("backups.deleted");
      }
      const health = await api.restoreSiteBackup(site.id, todo.backup.id);
      return health.level === "fail" ? t("backups.restoredBroken") : t("backups.restored");
    },
    onSuccess: (message) => {
      setOutcome(message);
      setPending(null);
      reload();
    },
  });
  const busy = act.isPending || Boolean(active.data);
  const what = (backup: Backup) =>
    t(`backups.kind.${backup.kind}`, { name: backup.target, version: backup.version ?? "" });
  const ask = (next: Pending) => {
    act.reset();
    setOutcome(null);
    setPending(next);
  };

  let dialog: { title: string; message: string; confirm: string; destructive: boolean } | null = null;
  if (pending?.action === "restore") {
    dialog = {
      title: t("backups.restoreTitle", { what: what(pending.backup) }),
      message: pending.backup.kind === "db" ? t("backups.restoreDbMessage") : t("backups.restoreMessage"),
      confirm: t("backups.restore"),
      destructive: pending.backup.kind === "db",
    };
  } else if (pending?.action === "delete") {
    dialog = {
      title: t("backups.deleteTitle", { what: what(pending.backup) }),
      message: pending.backup.status === "missing" ? t("backups.forgetMessage") : t("backups.deleteMessage"),
      confirm: pending.backup.status === "missing" ? t("backups.forget") : t("backups.delete"),
      destructive: true,
    };
  } else if (pending?.action === "clean") {
    dialog = {
      title: t("backups.cleanTitle"),
      message: t("backups.cleanMessage", { count: settings.data?.backupRetention ?? 5 }),
      confirm: t("backups.clean"),
      destructive: true,
    };
  }

  const keepCopy = useMutation({
    mutationFn: (backupId: string) => api.downloadSiteBackup(site.id, backupId),
    onSuccess: (copies) => queryClient.setQueryData(offsiteKey(site.id), copies),
  });

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="max-w-prose text-sm text-muted-foreground">{t("backups.intro")}</p>
        <div className="flex gap-2">
          <Button variant="outline" disabled={list.isFetching} onClick={() => void list.refetch()}>
            <RefreshCw className={list.isFetching ? "animate-spin" : undefined} aria-hidden="true" />
            {t("backups.refresh")}
          </Button>
          <Button
            variant="outline"
            disabled={busy || (list.data?.backups.length ?? 0) === 0}
            onClick={() => ask({ action: "clean" })}
          >
            {t("backups.clean")}
          </Button>
        </div>
      </div>
      {active.data ? <p className="text-sm text-muted-foreground">{t("backups.runActive")}</p> : null}
      {list.error ? <ErrorNote error={list.error} /> : null}
      {list.data && !list.data.checked ? (
        <div className="flex flex-col gap-2">
          <p className="flex items-start gap-2 text-sm">
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden="true" />
            {t("backups.notChecked")}
          </p>
          {list.data.problem ? <ErrorNote error={list.data.problem} /> : null}
        </div>
      ) : null}
      {outcome ? (
        <p role="status" className="flex items-center gap-2 text-sm">
          <CircleCheck className="size-4 shrink-0 text-success" aria-hidden="true" />
          {outcome}
        </p>
      ) : null}
      {list.isPending ? <LoadingBlocks count={3} /> : null}
      {list.data?.backups.length === 0 ? <EmptyState icon={Archive} message={t("backups.empty")} /> : null}

      {list.data && list.data.backups.length > 0 ? (
        <ul className="divide-y rounded-xl border">
          {list.data.backups.map((backup) => {
            const size = formatSize(backup.size, i18n.language);
            return (
              <li key={backup.id} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-sm">
                <div className="min-w-0">
                  <p className="truncate font-medium">{what(backup)}</p>
                  <p className="text-xs text-muted-foreground">
                    {formatDateTime(backup.createdAt, i18n.language)}
                    {size ? ` · ${size}` : null}
                    {backup.runId ? ` · ${t("backups.fromRun")}` : null}
                  </p>
                </div>
                <div className="flex shrink-0 items-center gap-2">
                  {backup.status === "available" ? null : (
                    <Badge variant={backup.status === "missing" ? "destructive" : "secondary"}>
                      {t(`backups.status.${backup.status}`)}
                    </Badge>
                  )}
                  {backup.status === "missing" ? null : (
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={busy}
                      onClick={() => ask({ action: "restore", backup })}
                    >
                      {t("backups.restore")}
                    </Button>
                  )}
                  {backup.status === "available" && !backup.location.startsWith("app:") ? (
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={busy || keepCopy.isPending}
                      title={t("backups.offsite.keepHint")}
                      onClick={() => keepCopy.mutate(backup.id)}
                    >
                      {t("backups.offsite.keep")}
                    </Button>
                  ) : null}
                  <Button size="sm" variant="ghost" disabled={busy} onClick={() => ask({ action: "delete", backup })}>
                    {backup.status === "missing" ? t("backups.forget") : t("backups.delete")}
                  </Button>
                </div>
              </li>
            );
          })}
        </ul>
      ) : null}

      {keepCopy.error ? <ErrorNote error={keepCopy.error} /> : null}
      <OffsiteCopies site={site} busy={busy} />

      {dialog && pending ? (
        <ConfirmDialog
          open
          onOpenChange={(open) => (open ? null : setPending(null))}
          title={dialog.title}
          message={dialog.message}
          confirmLabel={dialog.confirm}
          destructive={dialog.destructive}
          busy={act.isPending}
          error={act.error}
          onConfirm={() => act.mutate(pending)}
        />
      ) : null}
    </div>
  );
}
