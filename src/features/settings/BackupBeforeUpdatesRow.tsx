import { TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ConfirmDialog } from "@/components/ConfirmDialog";

import { OptionGroup } from "./OptionGroup";
import { useUpdateSettings } from "./useSettings";

const CHOICES = ["always", "skip"] as const;

/**
 * Whether plugin, theme and translation updates are backed up first. On by default;
 * switching it off is confirmed, because a broken update then cannot be put back.
 */
export function BackupBeforeUpdatesRow({ enabled }: { enabled: boolean }) {
  const { t } = useTranslation();
  const update = useUpdateSettings();
  const [confirming, setConfirming] = useState(false);

  return (
    <>
      <OptionGroup
        label={t("settings.backupBeforeUpdates.label")}
        description={t("settings.backupBeforeUpdates.description")}
        options={CHOICES.map((value) => ({ value, label: t(`settings.backupBeforeUpdates.${value}`) }))}
        value={enabled ? "always" : "skip"}
        onChange={(choice) => {
          if (choice === "always") {
            update.mutate({ backupBeforeUpdates: true });
          } else if (enabled) {
            update.reset();
            setConfirming(true);
          }
        }}
      />
      {enabled ? null : (
        <p className="-mt-2 flex items-start gap-2 pb-5 text-sm text-warning-text">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          {t("settings.backupBeforeUpdates.offNote")}
        </p>
      )}
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={t("settings.backupBeforeUpdates.confirmTitle")}
        message={t("settings.backupBeforeUpdates.confirmMessage")}
        confirmLabel={t("settings.backupBeforeUpdates.confirm")}
        destructive
        busy={update.isPending}
        error={update.error}
        onConfirm={() => update.mutate({ backupBeforeUpdates: false }, { onSuccess: () => setConfirming(false) })}
      />
    </>
  );
}
