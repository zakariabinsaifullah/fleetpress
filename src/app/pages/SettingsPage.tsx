import { useTranslation } from "react-i18next";

import { PageHeader } from "@/components/PageHeader";
import { useTheme } from "@/components/theme-context";
import { OptionGroup } from "@/features/settings/OptionGroup";
import { isLanguage, LANGUAGES, setLanguage } from "@/i18n";
import { THEMES } from "@/lib/theme";

export function SettingsPage() {
  const { t, i18n } = useTranslation();
  const { theme, setTheme } = useTheme();
  const language = isLanguage(i18n.language) ? i18n.language : "en";

  return (
    <>
      <PageHeader title={t("settings.title")} description={t("settings.description")} />
      <div className="max-w-2xl rounded-xl border px-6">
        <OptionGroup
          label={t("settings.language.label")}
          description={t("settings.language.description")}
          options={LANGUAGES.map((value) => ({ value, label: t(`languages.${value}`) }))}
          value={language}
          onChange={(next) => void setLanguage(next)}
        />
        <OptionGroup
          label={t("settings.theme.label")}
          description={t("settings.theme.description")}
          options={THEMES.map((value) => ({ value, label: t(`settings.theme.${value}`) }))}
          value={theme}
          onChange={setTheme}
        />
      </div>
    </>
  );
}
