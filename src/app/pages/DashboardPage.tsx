import { LayoutDashboard } from "lucide-react";
import { useTranslation } from "react-i18next";

import { EmptyState } from "@/components/EmptyState";
import { PageHeader } from "@/components/PageHeader";

export function DashboardPage() {
  const { t } = useTranslation();

  return (
    <>
      <PageHeader title={t("pages.dashboard.title")} />
      <EmptyState icon={LayoutDashboard} message={t("pages.dashboard.description")} />
    </>
  );
}
