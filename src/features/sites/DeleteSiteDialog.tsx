import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ConfirmDialog } from "@/components/ConfirmDialog";
import type { Site } from "@/lib/api";

import { useDeleteSite } from "./queries";

interface DeleteSiteDialogProps {
  site: Site;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Called once the site is gone, for example to leave its page. */
  onDeleted?: () => void;
}

/** Asks before deleting a site. Used on the site's page and in the site list. */
export function DeleteSiteDialog({ site, open, onOpenChange, onDeleted }: DeleteSiteDialogProps) {
  const { t } = useTranslation();
  const remove = useDeleteSite(site.id);
  const [alsoRemove, setAlsoRemove] = useState(false);
  // There is something on the server to remove only once an SSH site has been set up.
  const canRemoveFromServer = site.connectionMode === "ssh" && site.wpPath !== null;

  const changeOpen = (next: boolean) => {
    if (next) {
      remove.reset();
      setAlsoRemove(false);
    }
    onOpenChange(next);
  };

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={changeOpen}
      title={t("siteDetail.deleteDialog.title", { name: site.name })}
      message={t("siteDetail.deleteDialog.message")}
      confirmLabel={t("siteDetail.deleteDialog.confirm")}
      destructive
      busy={remove.isPending}
      error={remove.error}
      onConfirm={() =>
        remove.mutate(canRemoveFromServer && alsoRemove, {
          onSuccess: () => {
            onOpenChange(false);
            onDeleted?.();
          },
        })
      }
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
  );
}
