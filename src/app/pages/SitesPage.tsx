import { Globe } from "lucide-react";
import { useTranslation } from "react-i18next";

import { EmptyState } from "@/components/EmptyState";
import { PageHeader } from "@/components/PageHeader";

export function SitesPage() {
  const { t } = useTranslation();

  return (
    <>
      <PageHeader title={t("pages.sites.title")} />
      <EmptyState icon={Globe} message={t("pages.sites.description")} />
    </>
  );
}
