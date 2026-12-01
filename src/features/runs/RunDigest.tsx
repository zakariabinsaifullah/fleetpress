import { CircleCheck, TriangleAlert } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import type { Run, RunSite } from "@/lib/api";

import { digestOf } from "./preview";

/** "8 updated, 1 put back, 2 sites need you" after an update run, with links to those sites. */
export function RunDigest({ run, sites }: { run: Run; sites: RunSite[] }) {
  const { t } = useTranslation();
  const digest = digestOf(run.summary);
  if (!digest) {
    return null;
  }
  const needYou = sites.filter((site) => site.status === "failed" || site.status === "partial");
  const parts = [
    t("runs.digest.updated", { count: digest.updated }),
    digest.rolledBack > 0 ? t("runs.digest.rolledBack", { count: digest.rolledBack }) : null,
    digest.failed > 0 ? t("runs.digest.failed", { count: digest.failed }) : null,
    digest.blocked > 0 ? t("runs.digest.blocked", { count: digest.blocked }) : null,
  ].filter((part): part is string => part !== null);
  const Icon = needYou.length > 0 ? TriangleAlert : CircleCheck;

  return (
    <div className="mb-4 rounded-xl border p-4 text-sm">
      <p className="flex items-center gap-2 font-medium">
        <Icon className={needYou.length > 0 ? "size-4 text-warning" : "size-4 text-success"} aria-hidden="true" />
        {parts.join(", ")}
      </p>
      {needYou.length > 0 ? (
        <p className="mt-2">
          {t("runs.digest.needYou", { count: needYou.length })}{" "}
          {needYou.map((site, index) => (
            <span key={site.siteId}>
              {index > 0 ? ", " : null}
              <Link to={`/sites/${site.siteId}`} className="underline">
                {site.siteName}
              </Link>
            </span>
          ))}
        </p>
      ) : null}
    </div>
  );
}
