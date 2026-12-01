import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";

import { SettingRow } from "./SettingRow";
import { useUpdateSettings } from "./useSettings";

/** Settings → look installed versions up in a public vulnerability database (off by default). */
export function SecurityAlertsRow({ enabled }: { enabled: boolean }) {
  const { t } = useTranslation();
  const update = useUpdateSettings();
  return (
    <div className="rounded-xl border px-6">
      <SettingRow label={t("settings.security.label")} description={t("settings.security.description")}>
        <Button
          variant={enabled ? "default" : "outline"}
          aria-pressed={enabled}
          disabled={update.isPending}
          onClick={() => update.mutate({ securityAlerts: !enabled })}
        >
          {enabled ? t("settings.security.on") : t("settings.security.off")}
        </Button>
      </SettingRow>
      {update.error ? <ErrorNote error={update.error} /> : null}
    </div>
  );
}
