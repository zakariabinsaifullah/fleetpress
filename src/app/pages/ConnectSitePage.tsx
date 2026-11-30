import { ArrowLeft } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link, useParams } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { PageHeader } from "@/components/PageHeader";
import { ConnectSsh } from "@/features/connect/ConnectSsh";
import { useSite } from "@/features/sites/queries";

/** Connects a saved site. SSH has a guided flow; the plugin flow arrives in Phase 4. */
export function ConnectSitePage() {
  const { t } = useTranslation();
  const { id = "" } = useParams();
  const site = useSite(id);

  return (
    <div className="mx-auto max-w-3xl">
      <Link
        to={`/sites/${id}`}
        className="mb-4 inline-flex items-center gap-1.5 rounded-sm text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        <ArrowLeft className="size-4" aria-hidden="true" />
        {t("connect.back")}
      </Link>
      {site.error ? <ErrorNote error={site.error} /> : null}
      {site.isPending ? <p className="text-sm text-muted-foreground">{t("common.loading")}</p> : null}
      {site.data ? (
        <>
          <PageHeader title={t("connect.title", { name: site.data.name })} description={site.data.url} />
          {site.data.connectionMode === "ssh" ? (
            // Keyed by id so the flow starts fresh for another site.
            <ConnectSsh key={site.data.id} site={site.data} />
          ) : (
            <ErrorNote error={{ code: "connector_not_available", message: "" }} />
          )}
        </>
      ) : null}
    </div>
  );
}
