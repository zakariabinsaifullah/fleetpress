import { ListChecks } from "lucide-react";
import { useTranslation } from "react-i18next";

import { EmptyState } from "@/components/EmptyState";
import { PageHeader } from "@/components/PageHeader";

export function RunsPage() {
  const { t } = useTranslation();

  return (
    <>
      <PageHeader title={t("pages.runs.title")} />
      <EmptyState icon={ListChecks} message={t("pages.runs.description")} />
    </>
  );
}
