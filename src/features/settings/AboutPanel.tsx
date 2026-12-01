import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

import { Mono } from "@/components/Mono";
import { api } from "@/lib/api";

import { AppUpdate } from "./AppUpdate";

/** SPDX identifier of the app's licence; the same in every language. */
const LICENCE = "GPL-3.0-or-later";

/** Settings → About: the app's name, version and licence. */
export function AboutPanel() {
  const { t } = useTranslation();
  const version = useQuery({ queryKey: ["app-version"], queryFn: api.appVersion, staleTime: Infinity });

  return (
    <section aria-labelledby="about-heading" className="rounded-xl border px-6 py-5">
      <h2 id="about-heading" className="text-sm font-medium">
        {t("settings.about.label")}
      </h2>
      <dl className="mt-3 grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2 text-sm">
        <dt className="text-muted-foreground">{t("settings.about.app")}</dt>
        <dd>{t("app.name")}</dd>
        <dt className="text-muted-foreground">{t("settings.about.version")}</dt>
        <dd>{version.data ? <Mono>{version.data}</Mono> : "…"}</dd>
        <dt className="text-muted-foreground">{t("settings.about.licence")}</dt>
        <dd>
          <Mono>{LICENCE}</Mono>
        </dd>
      </dl>
      <p className="mt-3 text-sm text-muted-foreground">{t("settings.about.description")}</p>
      <AppUpdate />
    </section>
  );
}
