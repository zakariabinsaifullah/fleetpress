import { useMutation, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, FileDown, FileUp } from "lucide-react";
import { useRef, type ChangeEvent } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";

import { SettingRow } from "./SettingRow";

/** Settings → move to another computer: export the sites and settings, or import them. */
export function MoveDataRow() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const picker = useRef<HTMLInputElement>(null);
  const exportData = useMutation({ mutationFn: api.exportAppData });
  const importData = useMutation({
    mutationFn: api.importAppData,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["sites"] });
      void queryClient.invalidateQueries({ queryKey: ["settings"] });
    },
  });

  const readFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (file && !importData.isPending) {
      importData.mutate(await file.text());
    }
  };
  const report = importData.data;

  return (
    <div className="rounded-xl border px-6">
      <SettingRow label={t("settings.move.label")} description={t("settings.move.description")}>
        <Button variant="outline" disabled={exportData.isPending} onClick={() => exportData.mutate()}>
          <FileDown aria-hidden="true" />
          {t("settings.move.export")}
        </Button>
        <Button variant="outline" disabled={importData.isPending} onClick={() => picker.current?.click()}>
          <FileUp aria-hidden="true" />
          {importData.isPending ? t("settings.move.importing") : t("settings.move.import")}
        </Button>
        <input
          ref={picker}
          type="file"
          accept=".json,application/json"
          className="hidden"
          aria-hidden="true"
          tabIndex={-1}
          onChange={(event) => void readFile(event)}
        />
      </SettingRow>
      {exportData.data ? (
        <p role="status" className="flex items-start gap-2 pb-5 text-sm">
          <CircleCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
          {t("settings.move.exported", { file: exportData.data.fileName, folder: exportData.data.folder })}
        </p>
      ) : null}
      {report ? (
        <div role="status" className="flex flex-col gap-1 pb-5 text-sm">
          <p className="flex items-start gap-2">
            <CircleCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
            {t("settings.move.imported", { count: report.imported })}
          </p>
          {report.alreadyThere.length > 0 ? (
            <p className="text-muted-foreground">
              {t("settings.move.alreadyThere", { names: report.alreadyThere.join(", ") })}
            </p>
          ) : null}
          {report.failed.map((failure) => (
            <p key={failure.name} className="text-danger-text">
              {t("settings.move.failed", {
                name: failure.name,
                reason: t(`errors.${failure.code}.message`, { defaultValue: failure.message }),
              })}
            </p>
          ))}
        </div>
      ) : null}
      {exportData.error ? <ErrorNote error={exportData.error} /> : null}
      {importData.error ? <ErrorNote error={importData.error} /> : null}
    </div>
  );
}
