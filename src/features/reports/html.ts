import type { ClientReport } from "@/lib/api";

type Translate = (key: string, values?: Record<string, unknown>) => string;

/** Makes text safe to put inside HTML. */
export function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

/** A self-contained HTML page for a client: no scripts, no outside files. */
export function reportHtml(report: ClientReport, t: Translate, language: string, monthLabel: string): string {
  const e = escapeHtml;
  const title = report.tag
    ? t("reports.file.titleTag", { tag: report.tag, month: monthLabel })
    : t("reports.file.title", { month: monthLabel });
  const sites = report.sites
    .map((site) => {
      const updates =
        site.updates.length === 0
          ? `<p class="muted">${e(t("reports.file.noUpdates"))}</p>`
          : `<ul>${site.updates
              .map(
                (update) =>
                  `<li>${e(update.name)}${update.from && update.to ? ` <span class="muted">${e(update.from)} → ${e(update.to)}</span>` : ""}</li>`,
              )
              .join("")}</ul>`;
      const health = site.lastHealth ? t(`reports.file.health.${site.lastHealth}`) : t("reports.file.health.none");
      return `<section>
<h2>${e(site.name)}</h2>
<p class="muted">${e(site.url)}${site.wordpress ? ` · WordPress ${e(site.wordpress)}` : ""}</p>
<p>${e(t("reports.file.checks", { count: site.checks }))} · ${e(health)}${
        site.rolledBack > 0 ? ` · ${e(t("reports.file.rolledBack", { count: site.rolledBack }))}` : ""
      }</p>
${updates}
</section>`;
    })
    .join("\n");
  return `<!doctype html>
<html lang="${e(language)}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${e(title)}</title>
<style>
body { font: 15px/1.5 system-ui, sans-serif; max-width: 46rem; margin: 2rem auto; padding: 0 1rem; color: #1a1c20; }
h1 { font-size: 1.5rem; margin-bottom: .25rem; }
h2 { font-size: 1.1rem; margin: 0; }
section { border: 1px solid #e3e5e8; border-radius: .75rem; padding: 1rem 1.25rem; margin: 1rem 0; }
.muted { color: #6b7078; }
ul { margin: .5rem 0 0; padding-left: 1.25rem; }
</style>
</head>
<body>
<h1>${e(title)}</h1>
<p class="muted">${e(t("reports.file.summary", { sites: report.sites.length, updates: report.totalUpdates }))}</p>
${sites}
<p class="muted">${e(t("reports.file.footer"))}</p>
</body>
</html>
`;
}
