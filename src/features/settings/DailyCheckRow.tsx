import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { Settings } from "@/lib/api";

import { SettingRow } from "./SettingRow";
import { useUpdateSettings } from "./useSettings";

/** This computer's offset from UTC in minutes, as the backend expects it. */
export function utcOffsetMinutes(date: Date = new Date()): number {
  return -date.getTimezoneOffset();
}

/** Settings → check all sites every day at a set time, while FleetPress runs. */
export function DailyCheckRow({ settings }: { settings: Settings }) {
  const { t } = useTranslation();
  const update = useUpdateSettings();
  const [time, setTime] = useState(settings.dailyCheckTime ?? "08:00");
  const on = settings.dailyCheckTime !== null;
  const save = (value: string) => update.mutate({ dailyCheckTime: value, utcOffsetMinutes: utcOffsetMinutes() });

  return (
    <div className="rounded-xl border px-6">
      <SettingRow label={t("settings.dailyCheck.label")} description={t("settings.dailyCheck.description")}>
        <Input
          type="time"
          aria-label={t("settings.dailyCheck.time")}
          className="w-32 font-mono"
          value={time}
          onChange={(event) => {
            setTime(event.target.value);
            if (on && event.target.value) {
              save(event.target.value);
            }
          }}
        />
        <Button
          variant={on ? "default" : "outline"}
          aria-pressed={on}
          disabled={update.isPending || time === ""}
          onClick={() => save(on ? "" : time)}
        >
          {on ? t("settings.dailyCheck.on") : t("settings.dailyCheck.off")}
        </Button>
      </SettingRow>
      {on ? <p className="pb-5 text-sm text-muted-foreground">{t("settings.dailyCheck.tray")}</p> : null}
      {update.error ? <ErrorNote error={update.error} /> : null}
    </div>
  );
}
