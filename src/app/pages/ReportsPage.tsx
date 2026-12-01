import { useMutation } from "@tanstack/react-query";
import { CircleCheck, FileText } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { PageHeader } from "@/components/PageHeader";
import { Panel } from "@/components/Panel";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { selectClassName } from "@/components/ui/native-select";
import { reportHtml } from "@/features/reports/html";
import { tagsOf } from "@/features/runs/selection";
import { useSites } from "@/features/sites/queries";
import { api } from "@/lib/api";

function lastMonth(now: Date): string {
  const date = new Date(now.getFullYear(), now.getMonth() - 1, 1);
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}`;
}

/** Monthly reports for clients (one per tag), built from FleetPress's own records. */
export function ReportsPage() {
  const { t, i18n } = useTranslation();
  const sites = useSites();
  const tags = tagsOf(sites.data ?? []);
  const [tag, setTag] = useState("");
  const [month, setMonth] = useState(() => lastMonth(new Date()));
  const build = useMutation({ mutationFn: () => api.clientReport(tag || null, month) });
  const save = useMutation({
    mutationFn: async () => {
      const report = build.data ?? (await api.clientReport(tag || null, month));
      const [year, number] = month.split("-").map(Number);
      const label = new Intl.DateTimeFormat(i18n.language, { month: "long", year: "numeric" }).format(
        new Date(year ?? 2026, (number ?? 1) - 1, 1),
      );
      const html = reportHtml(report, (key, values) => t(key, values ?? {}), i18n.language, label);
      const slug =
        (tag || "all-sites")
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "-")
          .replace(/^-|-$/g, "") || "client";
      return api.saveReportFile(`fleetpress-report-${slug}-${month}.html`, html);
    },
  });
  const report = build.data;

  return (
    <>
      <PageHeader title={t("reports.title")} description={t("reports.description")} />
      <Panel title={t("reports.choose")}>
        <div className="flex flex-wrap items-end gap-3">
          <label className="flex flex-col gap-1 text-sm">
            {t("reports.client")}
            <select className={selectClassName()} value={tag} onChange={(event) => setTag(event.target.value)}>
              <option value="">{t("reports.allSites")}</option>
              {tags.map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
            </select>
          </label>
          <label className="flex flex-col gap-1 text-sm">
            {t("reports.month")}
            <Input type="month" className="w-44" value={month} onChange={(event) => setMonth(event.target.value)} />
          </label>
          <Button variant="outline" disabled={build.isPending || month === ""} onClick={() => build.mutate()}>
            {t("reports.preview")}
          </Button>
          <Button disabled={save.isPending || month === ""} onClick={() => save.mutate()}>
            <FileText aria-hidden="true" />
            {t("reports.save")}
          </Button>
        </div>
        {save.data ? (
          <p role="status" className="mt-3 flex items-start gap-2 text-sm">
            <CircleCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
            {t("reports.saved", { file: save.data.fileName, folder: save.data.folder })}
          </p>
        ) : null}
        {build.error ? <ErrorNote error={build.error} /> : null}
        {save.error ? <ErrorNote error={save.error} /> : null}
      </Panel>
      {report ? (
        <Panel title={t("reports.previewTitle")} className="mt-4">
          <p className="mb-3 text-sm text-muted-foreground">
            {t("reports.file.summary", { sites: report.sites.length, updates: report.totalUpdates })}
          </p>
          <ul className="divide-y text-sm">
            {report.sites.map((site) => (
              <li key={site.url} className="flex flex-wrap justify-between gap-2 py-2">
                <span className="font-medium">{site.name}</span>
                <span className="text-muted-foreground">
                  {t("reports.file.checks", { count: site.checks })} ·{" "}
                  {t("reports.updates", { count: site.updates.length })}
                  {site.rolledBack > 0 ? ` · ${t("reports.file.rolledBack", { count: site.rolledBack })}` : null}
                </span>
              </li>
            ))}
          </ul>
        </Panel>
      ) : null}
    </>
  );
}
