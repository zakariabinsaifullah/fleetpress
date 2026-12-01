import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { HardDriveDownload } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ConfirmDialog } from "@/components/ConfirmDialog";
import { Mono } from "@/components/Mono";
import { Panel } from "@/components/Panel";
import { Button } from "@/components/ui/button";
import { api, type Site } from "@/lib/api";
import { formatDateTime, formatSize } from "@/lib/format";

export const offsiteKey = (siteId: string) => ["offsite", siteId] as const;

/** Backup copies kept on this computer, each of which can be put back on the site. */
export function OffsiteCopies({ site, busy }: { site: Site; busy: boolean }) {
  const { t, i18n } = useTranslation();
  const queryClient = useQueryClient();
  const copies = useQuery({ queryKey: offsiteKey(site.id), queryFn: () => api.listOffsiteCopies(site.id) });
  const [confirming, setConfirming] = useState<string | null>(null);
  const restore = useMutation({
    mutationFn: (fileName: string) => api.restoreOffsiteCopy(site.id, fileName),
    onSuccess: () => setConfirming(null),
    onSettled: () => void queryClient.invalidateQueries({ queryKey: ["sites"] }),
  });

  if (!copies.data || copies.data.length === 0) {
    return null;
  }
  return (
    <Panel title={t("backups.offsite.title")}>
      <p className="mb-2 text-sm text-muted-foreground">{t("backups.offsite.intro")}</p>
      <ul className="divide-y text-sm">
        {copies.data.map((copy) => (
          <li key={copy.fileName} className="flex flex-wrap items-center justify-between gap-2 py-2">
            <span className="min-w-0">
              <Mono className="block truncate text-xs">{copy.fileName}</Mono>
              <span className="text-xs text-muted-foreground">
                {formatDateTime(new Date(copy.savedAt * 1000).toISOString(), i18n.language)} ·{" "}
                {formatSize(copy.size, i18n.language) ?? ""}
              </span>
            </span>
            <Button
              size="sm"
              variant="outline"
              disabled={busy || restore.isPending}
              onClick={() => setConfirming(copy.fileName)}
            >
              <HardDriveDownload aria-hidden="true" />
              {t("backups.offsite.restore")}
            </Button>
          </li>
        ))}
      </ul>
      <ConfirmDialog
        open={confirming !== null}
        onOpenChange={(open) => (open ? null : setConfirming(null))}
        title={t("backups.offsite.confirmTitle")}
        message={t("backups.offsite.confirmMessage", { name: confirming ?? "" })}
        confirmLabel={t("backups.offsite.restore")}
        busy={restore.isPending}
        error={restore.error}
        onConfirm={() => confirming && restore.mutate(confirming)}
      />
    </Panel>
  );
}
