import { useMutation } from "@tanstack/react-query";
import { CircleCheck, Download, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { api, events, type UpdateProgress } from "@/lib/api";

/** Settings → About: look for a newer FleetPress and install it. */
export function AppUpdate() {
  const { t } = useTranslation();
  const check = useMutation({ mutationFn: api.checkForUpdate });
  const install = useMutation({ mutationFn: api.installUpdate });
  const [progress, setProgress] = useState<UpdateProgress | null>(null);

  useEffect(() => {
    const subscription = events.onUpdateProgress(setProgress);
    return () => void subscription.then((stop) => stop());
  }, []);

  const result = check.data;
  const percent = progress?.total ? Math.round((progress.downloaded / progress.total) * 100) : null;

  return (
    <div className="mt-4 flex flex-col items-start gap-2 border-t pt-4 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <Button
          variant="outline"
          size="sm"
          disabled={check.isPending || install.isPending}
          onClick={() => check.mutate()}
        >
          <RefreshCw aria-hidden="true" />
          {check.isPending ? t("settings.about.checking") : t("settings.about.check")}
        </Button>
        {result?.state === "available" ? (
          <Button size="sm" disabled={install.isPending} onClick={() => install.mutate()}>
            <Download aria-hidden="true" />
            {install.isPending
              ? percent === null
                ? t("settings.about.installing")
                : t("settings.about.downloading", { percent })
              : t("settings.about.install", { version: result.version })}
          </Button>
        ) : null}
      </div>
      <p role="status" className="text-muted-foreground">
        {result?.state === "upToDate" ? (
          <span className="flex items-center gap-2 text-success-text">
            <CircleCheck className="size-4" aria-hidden="true" />
            {t("settings.about.upToDate")}
          </span>
        ) : null}
        {result?.state === "notConfigured" ? t("settings.about.notConfigured") : null}
        {result?.state === "available" ? t("settings.about.available", { version: result.version }) : null}
      </p>
      {check.error ? <ErrorNote error={check.error} /> : null}
      {install.error ? <ErrorNote error={install.error} /> : null}
    </div>
  );
}
