import { useEffect } from "react";
import { useTranslation } from "react-i18next";

import { useTheme } from "@/components/theme-context";
import { setLanguage } from "@/i18n";

import { utcOffsetMinutes } from "./DailyCheckRow";
import { useSettings, useUpdateSettings } from "./useSettings";

/**
 * Applies the saved language and theme once the backend has answered.
 *
 * The browser-side copies (localStorage) only make the first paint look right;
 * whenever they disagree with the database, the database wins.
 */
export function SettingsSync() {
  const { data } = useSettings();
  const { i18n } = useTranslation();
  const { theme, setTheme } = useTheme();

  useEffect(() => {
    if (!data) {
      return;
    }
    if (i18n.language !== data.language) {
      void setLanguage(data.language);
    }
    if (theme !== data.theme) {
      setTheme(data.theme);
    }
    // Only react to what the backend reports, not to local changes still being saved.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [data?.language, data?.theme]);

  // Keep the backend's idea of local time right (time zone or daylight saving changes).
  const offset = data?.utcOffsetMinutes;
  const { mutate: saveOffset } = useUpdateSettings();
  useEffect(() => {
    const now = utcOffsetMinutes();
    if (offset !== undefined && offset !== now) {
      saveOffset({ utcOffsetMinutes: now });
    }
  }, [offset, saveOffset]);

  return null;
}
