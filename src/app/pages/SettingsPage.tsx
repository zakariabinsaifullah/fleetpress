import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { PageHeader } from "@/components/PageHeader";
import { useTheme } from "@/components/theme-context";
import { LoadingBlocks } from "@/components/Skeleton";
import { BackupBeforeUpdatesRow } from "@/features/settings/BackupBeforeUpdatesRow";
import { AboutPanel } from "@/features/settings/AboutPanel";
import { AiSettings } from "@/features/settings/AiSettings";
import { DailyCheckRow } from "@/features/settings/DailyCheckRow";
import { SecurityAlertsRow } from "@/features/settings/SecurityAlertsRow";
import { DiagnosticsRow } from "@/features/settings/DiagnosticsRow";
import { MoveDataRow } from "@/features/settings/MoveDataRow";
import { NumberStepper } from "@/features/settings/NumberStepper";
import { OptionGroup } from "@/features/settings/OptionGroup";
import { useSettings, useUpdateSettings } from "@/features/settings/useSettings";
import { LANGUAGES, setLanguage, type Language } from "@/i18n";
import { BACKUP_RETENTION_MAX, BACKUP_RETENTION_MIN, CORE_POLICIES } from "@/lib/api";
import { THEMES, type Theme } from "@/lib/theme";

export function SettingsPage() {
  const { t } = useTranslation();
  const { setTheme } = useTheme();
  const settings = useSettings();
  const update = useUpdateSettings();

  const changeLanguage = (language: Language) => {
    // Apply at once so the screen responds immediately, then save.
    void setLanguage(language);
    update.mutate({ language });
  };
  const changeTheme = (theme: Theme) => {
    setTheme(theme);
    update.mutate({ theme });
  };

  return (
    <>
      <PageHeader title={t("settings.title")} description={t("settings.description")} />
      <div className="flex max-w-3xl flex-col gap-4">
        {settings.error ? <ErrorNote error={settings.error} /> : null}
        {update.error ? <ErrorNote error={update.error} /> : null}
        {settings.isPending ? <LoadingBlocks count={4} /> : null}

        {settings.data ? (
          <div className="rounded-xl border px-6">
            <OptionGroup
              label={t("settings.language.label")}
              description={t("settings.language.description")}
              options={LANGUAGES.map((value) => ({ value, label: t(`languages.${value}`) }))}
              value={settings.data.language}
              onChange={changeLanguage}
            />
            <OptionGroup
              label={t("settings.theme.label")}
              description={t("settings.theme.description")}
              options={THEMES.map((value) => ({ value, label: t(`settings.theme.${value}`) }))}
              value={settings.data.theme}
              onChange={changeTheme}
            />
            <OptionGroup
              label={t("settings.corePolicy.label")}
              description={t("settings.corePolicy.description")}
              options={CORE_POLICIES.map((value) => ({ value, label: t(`settings.corePolicy.${value}`) }))}
              value={settings.data.coreUpdatePolicy}
              onChange={(coreUpdatePolicy) => update.mutate({ coreUpdatePolicy })}
            />
            <NumberStepper
              label={t("settings.backupRetention.label")}
              description={t("settings.backupRetention.description")}
              decreaseLabel={t("settings.backupRetention.decrease")}
              increaseLabel={t("settings.backupRetention.increase")}
              value={settings.data.backupRetention}
              min={BACKUP_RETENTION_MIN}
              max={BACKUP_RETENTION_MAX}
              onChange={(backupRetention) => update.mutate({ backupRetention })}
            />
            <BackupBeforeUpdatesRow enabled={settings.data.backupBeforeUpdates} />
          </div>
        ) : null}
        {settings.data ? <DailyCheckRow settings={settings.data} /> : null}
        {settings.data ? <SecurityAlertsRow enabled={settings.data.securityAlerts} /> : null}
        {settings.data ? <AiSettings settings={settings.data} /> : null}
        <MoveDataRow />
        <DiagnosticsRow />
        <AboutPanel />
      </div>
    </>
  );
}
