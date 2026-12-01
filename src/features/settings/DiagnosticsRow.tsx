import { useMutation } from "@tanstack/react-query";
import { CircleCheck, FileDown } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";

import { SettingRow } from "./SettingRow";

/** Saves a support file with the app's log. Passwords, keys and codes are removed first. */
export function DiagnosticsRow() {
  const { t } = useTranslation();
  const save = useMutation({ mutationFn: api.exportDiagnostics });

  return (
    <div className="rounded-xl border px-6">
      <SettingRow label={t("settings.diagnostics.label")} description={t("settings.diagnostics.description")}>
        <Button variant="outline" disabled={save.isPending} onClick={() => save.mutate()}>
          <FileDown aria-hidden="true" />
          {save.isPending ? t("settings.diagnostics.saving") : t("settings.diagnostics.save")}
        </Button>
      </SettingRow>
      {save.data ? (
        <p role="status" className="flex items-start gap-2 pb-5 text-sm">
          <CircleCheck className="mt-0.5 size-4 shrink-0 text-emerald-600" aria-hidden="true" />
          {t("settings.diagnostics.saved", { file: save.data.fileName, folder: save.data.folder })}
        </p>
      ) : null}
      {save.error ? (
        <div className="pb-5">
          <ErrorNote error={save.error} />
        </div>
      ) : null}
    </div>
  );
}
