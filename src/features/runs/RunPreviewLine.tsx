import { ClipboardList } from "lucide-react";
import { useTranslation } from "react-i18next";

import type { CorePolicy, RunOptions, Site } from "@/lib/api";

import { previewRun } from "./preview";

/** "3 sites · 12 plugin updates · …" before an update run starts. */
export function RunPreviewLine(props: {
  sites: Site[];
  options: RunOptions;
  corePolicy: CorePolicy;
  backups: boolean;
}) {
  const { t } = useTranslation();
  const preview = previewRun(props.sites, props.options, props.corePolicy);
  const parts = [
    t("runs.preview.sites", { count: preview.sites }),
    t("runs.preview.plugins", { count: preview.plugins }),
    props.options.includeThemes ? t("runs.preview.themes", { count: preview.themes }) : null,
    props.options.includeCore && props.corePolicy !== "none"
      ? t("runs.preview.core", { count: preview.core })
      : t("runs.preview.coreOff"),
    props.options.includeTranslations ? t("runs.preview.translations", { count: preview.translations }) : null,
    props.backups ? t("runs.preview.backupsOn") : t("runs.preview.backupsOff"),
  ].filter((part): part is string => part !== null);

  return (
    <div role="status" className="flex items-start gap-2 rounded-lg border bg-muted/40 p-3 text-sm">
      <ClipboardList className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
      <p>
        {parts.join(" · ")}
        {preview.leftAlone > 0 ? (
          <span className="block text-muted-foreground">
            {t("runs.preview.leftAlone", { count: preview.leftAlone })}
          </span>
        ) : null}
      </p>
    </div>
  );
}
