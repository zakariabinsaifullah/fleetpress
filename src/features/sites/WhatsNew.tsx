import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { LoadingBlocks } from "@/components/Skeleton";
import { api } from "@/lib/api";

/** The changelog of a waiting plugin update, from WordPress.org, as plain text. */
export function WhatsNew({ slug, from, to }: { slug: string; from: string; to: string }) {
  const { t } = useTranslation();
  const changelog = useQuery({
    queryKey: ["changelog", slug, from, to],
    queryFn: () => api.updateChangelog(slug, from, to),
    staleTime: 6 * 60 * 60 * 1000,
  });
  if (changelog.isPending) {
    return <LoadingBlocks count={1} />;
  }
  if (changelog.error) {
    return <ErrorNote error={changelog.error} />;
  }
  const data = changelog.data;
  if (!data.available || data.entries.length === 0) {
    return <p className="text-xs text-muted-foreground">{t("siteDetail.updates.noChangelog")}</p>;
  }
  return (
    <div className="flex flex-col gap-2 rounded-lg bg-muted/40 p-3 text-xs">
      {data.entries.map((entry) => (
        <section key={entry.version}>
          <h3 className="font-mono font-medium">{entry.version}</h3>
          <ul className="mt-1 list-disc pl-4">
            {entry.lines.map((line, index) => (
              <li key={index}>{line}</li>
            ))}
          </ul>
        </section>
      ))}
      <p className="text-muted-foreground">{t("siteDetail.updates.changelogSource")}</p>
    </div>
  );
}
