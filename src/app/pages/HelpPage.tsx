import { CircleHelp } from "lucide-react";
import { useTranslation } from "react-i18next";

import { EmptyState } from "@/components/EmptyState";
import { PageHeader } from "@/components/PageHeader";

export function HelpPage() {
  const { t } = useTranslation();

  return (
    <>
      <PageHeader title={t("pages.help.title")} />
      <EmptyState icon={CircleHelp} message={t("pages.help.description")} />
    </>
  );
}
